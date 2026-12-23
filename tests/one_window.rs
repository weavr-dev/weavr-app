//! Two windows on one state folder would write over each other's text: the second start brings the
//! first window to the front. What is written is written whole.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::TestAppContext;
use support::*;
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::timeout;
use weavr_app::door::{GIVE_UP, Shut, enter, enter_within, first, next};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        Folder(std::env::temp_dir().join(format!("weavr-app-door-{name}-{}", std::process::id())))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn a_second_start_hands_its_folder_to_the_first_window() {
    let root = Folder::new("second");
    let (knocks, mut heard) = unbounded_channel();
    let door = enter(&root.0, "", &knocks).await.unwrap().expect("nobody else is there");
    let window = tokio::spawn(async move {
        let mut folders = Vec::new();
        for _ in 0..2 {
            let knock = heard.recv().await.unwrap();
            folders.push(knock.folder);
            knock.done.send(()).unwrap();
        }
        folders
    });
    assert!(enter(&root.0, r"C:\code\çay", &knocks).await.unwrap().is_none());
    assert!(enter(&root.0, "", &knocks).await.unwrap().is_none());
    assert_eq!(window.await.unwrap(), [r"C:\code\çay", ""]);
    drop(door);
    assert!(enter(&root.0, "", &knocks).await.unwrap().is_some(), "the window was closed");
}

/// Another state folder is another Weavr.
#[tokio::test]
async fn windows_of_other_state_folders_do_not_meet() {
    let (one, two) = (Folder::new("one"), Folder::new("two"));
    let (knocks, _heard) = unbounded_channel();
    let _one = enter(&one.0, "", &knocks).await.unwrap().unwrap();
    assert!(enter(&two.0, "", &knocks).await.unwrap().is_some());
}

/// Started again while the window goes: that one cannot come to the front any more.
#[tokio::test]
async fn a_window_that_is_closing_is_waited_for() {
    let root = Folder::new("closing");
    let (knocks, heard) = unbounded_channel();
    let door = enter(&root.0, "", &knocks).await.unwrap().unwrap();
    drop(heard);
    let waits = {
        let (root, knocks) = (root.0.clone(), knocks.clone());
        tokio::spawn(async move { enter(&root, "", &knocks).await.unwrap().is_some() })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(first(&root.0, &knocks).unwrap().is_none(), "it still holds the lock");
    drop(door);
    assert!(waits.await.unwrap());
}

/// The person sees why nothing opens, and soon. What was asked for meanwhile is not carried out
/// when the window answers again: whoever asked has gone on.
#[tokio::test]
async fn a_window_that_hangs_is_given_up() {
    assert!(GIVE_UP <= Duration::from_secs(10));
    let root = Folder::new("hangs");
    let (knocks, mut heard) = unbounded_channel();
    let _door = enter(&root.0, "", &knocks).await.unwrap().unwrap();
    let began = Instant::now();
    let given_up = enter_within(Duration::from_millis(500), &root.0, r"C:\code\shop-api", &knocks).await;
    assert!(matches!(given_up, Err(Shut::NoAnswer)));
    assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
    assert!(!heard.is_empty(), "the window was told");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(timeout(Duration::from_millis(200), next(&mut heard)).await.is_err(), "it was carried out after all");
    // One that still waits is.
    let window = tokio::spawn(async move {
        let knock = next(&mut heard).await.unwrap();
        knock.done.send(()).unwrap();
        knock.folder
    });
    assert!(enter(&root.0, r"C:\code\shop-web", &knocks).await.unwrap().is_none());
    assert_eq!(window.await.unwrap(), r"C:\code\shop-web");
}

/// The system keeps what was sent to a program that stood still as a whole.
#[cfg(windows)]
#[tokio::test]
async fn what_somebody_left_behind_who_has_gone_is_not_carried_out() {
    use std::io::Write;
    let root = Folder::new("gone");
    let (knocks, mut heard) = unbounded_channel();
    let _door = enter(&root.0, "", &knocks).await.unwrap().unwrap();
    let pipe = std::fs::read_to_string(root.0.join("app.door")).unwrap();
    let mut sender = std::fs::OpenOptions::new().read(true).write(true).open(pipe).unwrap();
    sender.write_all(b"\x07\0\0\0C:/code").unwrap();
    drop(sender);
    assert!(timeout(Duration::from_millis(300), next(&mut heard)).await.is_err());
}

/// As Windows does when the open window runs as administrator and this one does not.
#[cfg(windows)]
#[tokio::test]
async fn a_window_that_may_not_be_spoken_to_is_another_reason() {
    use tokio::net::windows::named_pipe::ServerOptions;
    let root = Folder::new("rights");
    let (knocks, _heard) = unbounded_channel();
    let _door = enter(&root.0, "", &knocks).await.unwrap().unwrap();
    let name = format!(r"\\.\pipe\weavr-app-test-rights-{}", std::process::id());
    let _nobody_may_write = ServerOptions::new().access_inbound(false).create(&name).unwrap();
    std::fs::write(root.0.join("app.door"), name).unwrap();
    let began = Instant::now();
    assert!(matches!(enter(&root.0, "", &knocks).await, Err(Shut::NotAllowed)));
    assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
}

#[tokio::test]
async fn a_state_folder_that_cannot_be_written_is_named() {
    let file = Folder::new("file");
    std::fs::write(&file.0, "no folder").unwrap();
    let (knocks, _heard) = unbounded_channel();
    let root = file.0.join("state");
    match enter(&root, "", &knocks).await {
        Err(Shut::Folder(folder, _)) => assert_eq!(folder, root),
        other => panic!("{:?}", other.map(|door| door.is_some())),
    }
    std::fs::remove_file(&file.0).unwrap();
}

/// A crash in the middle must not leave half a file: the old one stays until the new one is whole.
#[gpui::test]
fn settings_are_written_beside_and_put_in_place(cx: &mut TestAppContext) {
    let (_fake, shell, cx) = at_work(cx);
    let file = shell.read_with(cx, |s, _| s.settings_file.clone());
    std::fs::write(&file, "as it was").unwrap();
    let same_file = Folder(file.with_extension("same"));
    std::fs::hard_link(&file, &same_file.0).unwrap();
    shell.update(cx, |s, cx| s.save_settings(cx));
    assert_eq!(std::fs::read_to_string(&same_file.0).unwrap(), "as it was", "it was not written into");
    assert!(std::fs::read_to_string(&file).unwrap().contains("text_size"));
    std::fs::remove_file(&same_file.0).unwrap();
}
