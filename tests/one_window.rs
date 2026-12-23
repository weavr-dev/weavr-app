//! Two windows on one state folder would write over each other's text: the second start brings the
//! first window to the front. What is written is written whole.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::path::PathBuf;

use gpui::TestAppContext;
use support::*;
use tokio::sync::mpsc::unbounded_channel;
use weavr_app::door::{enter, first};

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
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(first(&root.0, &knocks).unwrap().is_none(), "it still holds the lock");
    drop(door);
    assert!(waits.await.unwrap());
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
