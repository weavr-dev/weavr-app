//! The link against the real service, with a private folder. Runs when `WEAVR_CORE` names its
//! program, and otherwise says that it was skipped.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::io::Write;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use weavr_app::link::{End, Link, Look, Send, Trouble, Update, serve};
use weavr_client::{Request, Response, StatePaths, shutdown};

async fn until<T>(updates: &mut UnboundedReceiver<Update>, wanted: impl Fn(&Update) -> Option<T>) -> T {
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Some(found) = wanted(&updates.recv().await.expect("the link ended")) {
                return found;
            }
        }
    })
    .await
    .expect("it did not come")
}

fn look(update: &Update) -> Option<Look> {
    match update {
        Update::Look(look) => Some(*look.clone()),
        _ => None,
    }
}

/// Stops the service also when the test fails before it does.
struct Stop(StatePaths);

impl Drop for Stop {
    fn drop(&mut self) {
        let paths = self.0.clone();
        let stop = move || tokio::runtime::Runtime::new().map(|now| now.block_on(async { shutdown(&paths).await.is_ok() }));
        let _ = std::thread::spawn(stop).join();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_is_shown_and_the_service_can_go_and_come_back() {
    if std::env::var_os("WEAVR_CORE").is_none() {
        // Not eprintln: the test runner keeps that to itself when a test passes.
        let _ = writeln!(std::io::stderr(), "SKIPPED: the test against a real core; WEAVR_CORE names none");
        return;
    }
    let root = std::env::temp_dir().join(format!("weavr-app-service-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let paths = StatePaths::at(&root);
    let _stop = Stop(paths.clone());
    let (link, ends) = Link::pair();
    let mut updates = serve(&tokio::runtime::Handle::current(), paths.clone(), ends);
    until(&mut updates, look).await;

    let start = || Request::StartSession {
        alias: Some("api".into()),
        program: None,
        args: vec![],
        cwd: root.clone(),
        cols: 80,
        rows: 24,
    };
    let Response::Session { session } = link.ask(start()).await.unwrap().unwrap() else { panic!("not started") };
    let mut view = link.attach(&session.id);
    view.send.send(Send::Resize(90, 20)).unwrap();
    view.send.send(Send::Input(b"echo one^two\r".to_vec())).unwrap();
    let seen = tokio::time::timeout(Duration::from_secs(20), async {
        while !view.screen.parser().screen().contents().contains("onetwo") {
            view.dirty.recv().await.expect("the view ended");
            view.screen.drawn();
        }
    });
    assert!(seen.await.is_ok(), "{}", view.screen.parser().screen().contents());

    view.send.send(Send::Input(b"exit 3\r".to_vec())).unwrap();
    tokio::time::timeout(Duration::from_secs(20), async {
        while view.dirty.recv().await.is_some() {
            view.screen.drawn()
        }
    })
    .await
    .expect("it did not end");
    assert_eq!(view.screen.end(), Some(End::Exited(Some(3))));

    // A layout that somebody else changed meanwhile is refused, by the word that the app knows.
    let open = Request::OpenWorkspace { path: root.clone(), cols: 80, rows: 24, empty: true, ended: true };
    let Response::Workspace { revision, mut layout, .. } = link.ask(open).await.unwrap().unwrap() else { panic!("not opened") };
    layout.tabs[0].title = Some("checkout".into());
    let save = |revision| Request::SaveLayout { path: root.clone(), layout: (*layout).clone(), revision: Some(revision) };
    let Response::LayoutSaved { revision: next } = link.ask(save(revision)).await.unwrap().unwrap() else { panic!("no") };
    assert_ne!(next, revision);
    let refused = link.ask(save(revision)).await.unwrap().unwrap();
    assert_eq!(refused, Response::Error { code: "layout_changed".into() });

    // Its last screen is still there for a window that is opened later, in a pane of another size.
    let mut later = link.attach(&session.id);
    later.send.send(Send::Resize(60, 10)).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(20), async { while later.dirty.recv().await.is_some() {} });
    ended.await.expect("the last screen did not come");
    assert_eq!(later.screen.end(), Some(End::Exited(Some(3))));
    let seen = later.screen.parser().screen().contents();
    assert!(seen.contains("onetwo"), "{seen}");

    shutdown(&paths).await.unwrap();
    until(&mut updates, |u| (*u == Update::Down(Trouble::Lost)).then_some(())).await;
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    link.look_now();
    until(&mut updates, look).await;
    // The connection of the time before is not used any more.
    assert!(matches!(link.ask(Request::ListSessions).await.unwrap(), Ok(Response::Sessions { .. })));

    shutdown(&paths).await.unwrap();
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    std::fs::remove_dir_all(root).unwrap();
}
