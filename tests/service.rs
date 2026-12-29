//! The link against the real service, with a private folder. Runs when `WEAVR_CORE` names its
//! program, and otherwise says that it was skipped.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::io::Write;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;
use weavr_app::link::{End, Link, Look, Send, Trouble, Update, serve};
use weavr_client::{CONTRACT, Request, Response, StatePaths, shutdown};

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

    // A view that nobody sees types there as well, and the terminal keeps the size of the other one.
    let mut unseen = link.attach(&session.id);
    unseen.send.send(Send::Resize(0, 0)).unwrap();
    tokio::time::timeout(Duration::from_secs(20), unseen.dirty.recv()).await.unwrap().unwrap();
    assert_eq!(unseen.screen.end(), None);
    unseen.send.send(Send::Input(b"cls & mode con & echo three^four & echo one^two\r".to_vec())).unwrap();
    let seen = tokio::time::timeout(Duration::from_secs(20), async {
        while !view.screen.parser().screen().contents().contains("threefour") {
            view.dirty.recv().await.expect("the view ended");
            view.screen.drawn();
        }
    });
    let is_there = seen.await.is_ok();
    let shown = view.screen.parser().screen().contents();
    assert!(is_there && [" 90", " 20"].iter().all(|size| shown.contains(size)), "{shown}");
    drop(unseen);
    // One of a terminal that is not there gives the same sign, and has ended.
    let mut none = link.attach("ses_00000000000000000000000000000000");
    none.send.send(Send::Resize(0, 0)).unwrap();
    tokio::time::timeout(Duration::from_secs(20), none.dirty.recv()).await.unwrap().unwrap();
    assert_eq!(none.screen.end(), Some(End::CutOff));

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
    let open = || {
        let path = root.clone();
        Request::OpenWorkspace { path, cols: 80, rows: 24, empty: true, ended: true, go_on: None, unseen: false }
    };
    let Response::Workspace { revision, mut layout, .. } = link.ask(open()).await.unwrap().unwrap() else { panic!("not opened") };
    layout.tabs[0].title = Some("checkout".into());
    let pane = weavr_app_model::panes::panes(&layout.tabs[0])[0].0;
    layout.assign(pane, weavr_types::SessionId::parse(&session.id).unwrap());
    let save = |revision| Request::SaveLayout {
        path: root.clone(),
        layout: (*layout).clone(),
        revision: Some(revision),
        knows_pins: true,
    };
    let Response::LayoutSaved { revision: next } = link.ask(save(revision)).await.unwrap().unwrap() else { panic!("no") };
    assert_ne!(next, revision);
    let refused = link.ask(save(revision)).await.unwrap().unwrap();
    assert_eq!(refused, Response::Error { code: "layout_changed".into() });

    // One that leaves the tabs, as a helper that finished does by itself, keeps its last screen and
    // can have a tab again. The workspace is looked at in between, as when the window comes to the front.
    let mut without = (*layout).clone();
    without.close(pane);
    let left = Request::SaveLayout { path: root.clone(), layout: without, revision: Some(next), knows_pins: true };
    assert!(matches!(link.ask(left).await.unwrap().unwrap(), Response::LayoutSaved { .. }));
    let Response::Workspace { revision, layout: mut again, .. } = link.ask(open()).await.unwrap().unwrap() else {
        panic!("not opened")
    };
    let id = weavr_types::SessionId::parse(&session.id).unwrap();
    assert!(again.sessions().is_empty() && again.has(&id));
    let pane = again.new_tab("1");
    again.assign(pane, id);
    let back = Request::SaveLayout { path: root.clone(), layout: *again, revision: Some(revision), knows_pins: true };
    assert!(matches!(link.ask(back).await.unwrap().unwrap(), Response::LayoutSaved { .. }));

    // Its last screen is still there for a window that is opened later, in a pane of another size.
    let mut later = link.attach(&session.id);
    later.send.send(Send::Resize(60, 10)).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(20), async { while later.dirty.recv().await.is_some() {} });
    ended.await.expect("the last screen did not come");
    assert_eq!(later.screen.end(), Some(End::Exited(Some(3))));
    let seen = later.screen.parser().screen().contents();
    assert!(seen.contains("onetwo"), "{seen}");
    assert!(!later.screen.lost());

    shutdown(&paths).await.unwrap();
    until(&mut updates, |u| (*u == Update::Down(Trouble::Lost)).then_some(())).await;
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    link.look_now();
    until(&mut updates, look).await;
    // The connection of the time before is not used any more.
    assert!(matches!(link.ask(Request::ListSessions).await.unwrap(), Ok(Response::Sessions { .. })));

    // Its pane keeps it, but the service does not have its last screen any more, and shows that.
    let Response::Workspace { sessions, .. } = link.ask(open()).await.unwrap().unwrap() else { panic!("not opened") };
    let kept = sessions.iter().find(|s| s.id == session.id).expect("its pane keeps it");
    assert_eq!((kept.exit_code, kept.left), (Some(3), false));
    let mut gone = link.attach(&session.id);
    gone.send.send(Send::Resize(60, 10)).unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(20), async { while gone.dirty.recv().await.is_some() {} });
    ended.await.expect("its end did not come");
    assert_eq!(gone.screen.end(), Some(End::Exited(Some(3))));
    assert!(gone.screen.lost());

    shutdown(&paths).await.unwrap();
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    std::fs::remove_dir_all(root).unwrap();
}

/// The service keeps the places of workspaces, also over its own end, and the order of tabs.
#[tokio::test(flavor = "multi_thread")]
async fn places_are_kept_by_the_service() {
    if std::env::var_os("WEAVR_CORE").is_none() {
        let _ = writeln!(std::io::stderr(), "SKIPPED: the test of places against a real core; WEAVR_CORE names none");
        return;
    }
    let root = std::env::temp_dir().join(format!("weavr-app-places-{}", std::process::id()));
    let folders = ["blog", "shop", "tools"].map(|name| root.join(name));
    folders.iter().for_each(|folder| std::fs::create_dir_all(folder).unwrap());
    let paths = StatePaths::at(&root);
    let _stop = Stop(paths.clone());
    let (link, ends) = Link::pair();
    let mut updates = serve(&tokio::runtime::Handle::current(), paths.clone(), ends);
    if until(&mut updates, look).await.contract < 5 {
        let _ = writeln!(std::io::stderr(), "SKIPPED: the test of places; this core is older");
        return;
    }
    let open = |folder: &std::path::PathBuf| Request::OpenWorkspace {
        path: folder.clone(),
        cols: 80,
        rows: 24,
        empty: true,
        ended: true,
        go_on: None,
        unseen: false,
    };
    for folder in &folders {
        assert!(matches!(link.ask(open(folder)).await.unwrap(), Ok(Response::Workspace { .. })));
    }
    let Response::Workspace { revision, mut layout, .. } = link.ask(open(&folders[1])).await.unwrap().unwrap() else {
        panic!("not opened")
    };
    // A tab without a terminal does not come back, so each gets one.
    for name in ["one", "two", "three"] {
        let start =
            Request::StartSession { alias: None, program: None, args: vec![], cwd: folders[1].clone(), cols: 80, rows: 24 };
        let Response::Session { session } = link.ask(start).await.unwrap().unwrap() else { panic!("not started") };
        let pane = layout.new_tab(name);
        layout.assign(pane, weavr_types::SessionId::parse(&session.id).unwrap());
        layout.tabs.last_mut().unwrap().title = Some(name.into());
    }
    layout.move_tab(0, 2);
    let save =
        Request::SaveLayout { path: folders[1].clone(), layout: (*layout).clone(), revision: Some(revision), knows_pins: true };
    assert!(matches!(link.ask(save).await.unwrap(), Ok(Response::LayoutSaved { .. })));
    let wanted = [&folders[2], &folders[0], &folders[1]].map(Clone::clone);
    let order = Request::OrderWorkspaces { paths: wanted.to_vec() };
    assert_eq!(link.ask(order).await.unwrap().unwrap(), Response::Saved);

    let in_order = move |update: &Update| {
        let mut list: Vec<_> = look(update)?.workspaces.into_iter().map(|w| (w.place, w.path)).collect();
        list.sort();
        let names = |p: &std::path::PathBuf| p.file_name().unwrap().to_owned();
        let same = list.iter().map(|(_, path)| names(path)).eq(wanted.iter().map(names));
        (same && list.iter().all(|(place, _)| place.is_some())).then_some(())
    };
    link.look_now();
    until(&mut updates, &in_order).await;
    shutdown(&paths).await.unwrap();
    until(&mut updates, |u| (*u == Update::Down(Trouble::Lost)).then_some(())).await;
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    link.look_now();
    until(&mut updates, &in_order).await;
    let Response::Workspace { layout, .. } = link.ask(open(&folders[1])).await.unwrap().unwrap() else { panic!("not opened") };
    assert_eq!(layout.tabs.iter().map(|t| t.title.as_deref().unwrap()).collect::<Vec<_>>(), ["two", "three", "one"]);

    shutdown(&paths).await.unwrap();
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    std::fs::remove_dir_all(root).unwrap();
}

/// `conversation-4` AC-9: a service knows messages between people from contract 10 on. An earlier
/// one refuses them by name, and everything else is looked at as before.
#[tokio::test(flavor = "multi_thread")]
async fn messages_are_there_when_the_service_knows_them() {
    if std::env::var_os("WEAVR_CORE").is_none() {
        let _ = writeln!(std::io::stderr(), "SKIPPED: the test of messages against a real core; WEAVR_CORE names none");
        return;
    }
    let root = std::env::temp_dir().join(format!("weavr-app-messages-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let account = serde_json::json!({"server": "http://127.0.0.1:9", "account_id": "acc_1", "login": "deniz",
        "device_id": "dev_1", "device_name": "deniz-pc", "team": null});
    std::fs::write(root.join("account.json"), account.to_string()).unwrap();
    let paths = StatePaths::at(&root);
    let _stop = Stop(paths.clone());
    let (link, ends) = Link::pair();
    let mut updates = serve(&tokio::runtime::Handle::current(), paths.clone(), ends);
    let seen = until(&mut updates, look).await;
    assert_eq!(seen.talk.is_some(), seen.contract >= 10, "contract {}", seen.contract);
    assert_eq!(seen.older, seen.contract < CONTRACT);
    assert!(seen.account.is_some() && seen.link.is_some());
    // The same connection goes on, and a surface that asks all the same is told why not.
    let reply = link.ask(Request::Talk { known: None, sealed: false }).await.unwrap().unwrap();
    let refused = matches!(&reply, Response::Error { code } if code == "unsupported_request");
    assert_eq!(refused, seen.contract < 10, "{reply:?}");
    assert!(matches!(link.ask(Request::ListSessions).await.unwrap(), Ok(Response::Sessions { .. })));

    shutdown(&paths).await.unwrap();
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    std::fs::remove_dir_all(root).unwrap();
}

/// A pretended agent that was typed in a shell when the service stopped: the app's own order,
/// first `StartAgain` and then the layout, brings it back in its pane. `WEAVR_FAKE_AGENT` names
/// the program, which has to be the first `claude` on the `PATH`, and `CLAUDE_CONFIG_DIR` an empty
/// folder for what it records.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_typed_in_a_shell_goes_on_in_its_pane() {
    let Some(agent) = std::env::var_os("WEAVR_FAKE_AGENT").filter(|_| std::env::var_os("WEAVR_CORE").is_some()) else {
        let _ = writeln!(std::io::stderr(), "SKIPPED: the test with a typed agent; WEAVR_FAKE_AGENT names none");
        return;
    };
    let root = std::env::temp_dir().join(format!("weavr-app-typed-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let paths = StatePaths::at(&root);
    let _stop = Stop(paths.clone());
    let (link, ends) = Link::pair();
    let mut updates = serve(&tokio::runtime::Handle::current(), paths.clone(), ends);
    until(&mut updates, look).await;
    let ask = async |request| link.ask(request).await.unwrap().unwrap();
    let open = || Request::OpenWorkspace {
        path: root.clone(),
        cols: 80,
        rows: 24,
        empty: true,
        ended: true,
        go_on: None,
        unseen: false,
    };
    let start = |session: &str, going_on| Request::StartAgain { session: session.into(), going_on, cols: 100, rows: 30 };

    let shell =
        Request::StartSession { alias: Some("api".into()), program: None, args: vec![], cwd: root.clone(), cols: 80, rows: 24 };
    let Response::Session { session: first } = ask(shell).await else { panic!("not started") };
    let Response::Workspace { revision, mut layout, .. } = ask(open()).await else { panic!("not opened") };
    let pane = layout.new_tab("1");
    layout.assign(pane, weavr_types::SessionId::parse(&first.id).unwrap());
    let save = |layout: &weavr_types::Layout, revision| Request::SaveLayout {
        path: root.clone(),
        layout: layout.clone(),
        revision: Some(revision),
        knows_pins: true,
    };
    assert!(matches!(ask(save(&layout, revision)).await, Response::LayoutSaved { .. }));

    let see = async |view: &mut weavr_app::link::Attachment, wanted: &str| {
        let seen = tokio::time::timeout(Duration::from_secs(20), async {
            while !view.screen.parser().screen().contents().contains(wanted) {
                view.dirty.recv().await.expect("the view ended");
                view.screen.drawn();
            }
        });
        assert!(seen.await.is_ok(), "never {wanted}: {}", view.screen.parser().screen().contents());
    };
    let mut view = link.attach(&first.id);
    view.send.send(Send::Resize(80, 24)).unwrap();
    let typed = format!("\"{}\"\r", std::path::Path::new(&agent).display());
    view.send.send(Send::Input(typed.into_bytes())).unwrap();
    see(&mut view, "fix lint errors").await;
    view.send.send(Send::Input(b"typed\r".to_vec())).unwrap();
    see(&mut view, "LIVE ANSWER: typed").await;
    assert_eq!(ask(start(&first.id, true)).await, Response::Error { code: "still_running".into() });

    shutdown(&paths).await.unwrap();
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    until(&mut updates, |u| (*u == Update::Down(Trouble::Lost)).then_some(())).await;
    link.look_now();
    until(&mut updates, look).await;
    let Response::Workspace { revision, mut layout, sessions, .. } = ask(open()).await else { panic!("not opened") };
    let ended = sessions.iter().find(|s| s.id == first.id).expect("its pane keeps it");
    assert_eq!((ended.continues, ended.left), (Some(weavr_types::Continues::Yes), true));

    let Response::Session { session: again } = ask(start(&first.id, true)).await else { panic!("not again") };
    assert_eq!(again.alias, "api");
    layout.assign(pane, weavr_types::SessionId::parse(&again.id).unwrap());
    assert!(matches!(ask(save(&layout, revision)).await, Response::LayoutSaved { .. }));
    let mut view = link.attach(&again.id);
    view.send.send(Send::Resize(80, 24)).unwrap();
    see(&mut view, "Resumed").await;
    // What was started again is forgotten: a second click could not start it twice either.
    assert_eq!(ask(start(&first.id, true)).await, Response::NotFound);

    shutdown(&paths).await.unwrap();
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    std::fs::remove_dir_all(root).unwrap();
}

/// Until nothing runs in these: a shell that has just started may still be reading its settings.
async fn idle(link: &Link, sessions: Vec<String>) {
    let going = Request::GoingOn { sessions };
    let quiet = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            match link.ask(going.clone()).await.unwrap().unwrap() {
                Response::GoingOn { sessions } if sessions.is_empty() => return,
                Response::GoingOn { .. } => tokio::time::sleep(Duration::from_millis(200)).await,
                other => panic!("{other:?}"),
            }
        }
    });
    quiet.await.expect("something runs in them");
}

/// As the window does it: until the new one answers.
async fn restart(link: &Link, updates: &mut UnboundedReceiver<Update>) {
    assert!(matches!(link.ask(Request::StopDaemon).await.unwrap(), Ok(Response::Stopped)));
    until(updates, |u| matches!(u, Update::Down(_)).then_some(())).await;
    let back = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            link.look_now();
            tokio::time::sleep(Duration::from_millis(500)).await;
            if matches!(link.ask(Request::ListSessions).await.unwrap(), Ok(Response::Sessions { .. })) {
                return;
            }
        }
    });
    back.await.expect("it did not come back");
}

/// What the button "Restart Weavr now" and closing a tab do, step by step.
#[tokio::test(flavor = "multi_thread")]
async fn after_a_restart_an_idle_shell_goes_on_in_its_pane() {
    if std::env::var_os("WEAVR_CORE").is_none() {
        let _ = writeln!(std::io::stderr(), "SKIPPED: the test of a restart against a real core; WEAVR_CORE names none");
        return;
    }
    let root = std::env::temp_dir().join(format!("weavr-app-restart-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let paths = StatePaths::at(&root);
    let _stop = Stop(paths.clone());
    let (link, ends) = Link::pair();
    let mut updates = serve(&tokio::runtime::Handle::current(), paths.clone(), ends);
    until(&mut updates, look).await;
    let open = |go_on| Request::OpenWorkspace {
        path: root.clone(),
        cols: 80,
        rows: 24,
        empty: false,
        ended: true,
        go_on,
        unseen: false,
    };
    let Response::Workspace { layout, .. } = link.ask(open(None)).await.unwrap().unwrap() else { panic!("not opened") };
    let old = weavr_app_model::panes::terminals_in(&layout.tabs[0]).remove(0);

    idle(&link, vec![old.clone()]).await;
    restart(&link, &mut updates).await;
    let Response::Workspace { layout, went_on, .. } = link.ask(open(Some(Vec::new()))).await.unwrap().unwrap() else {
        panic!("not opened")
    };
    assert_eq!((went_on.len(), went_on[0].old.as_str(), &went_on[0].refused), (1, old.as_str(), &None));
    let new = went_on[0].new.clone().unwrap();
    assert_eq!(weavr_app_model::panes::terminals_in(&layout.tabs[0]), std::slice::from_ref(&new));
    // Opened again: nothing goes on twice.
    let Response::Workspace { went_on, .. } = link.ask(open(Some(Vec::new()))).await.unwrap().unwrap() else { panic!("no") };
    assert!(went_on.is_empty());
    assert!(matches!(link.ask(Request::Terminate { target: new }).await.unwrap(), Ok(Response::Session { .. })));

    shutdown(&paths).await.unwrap();
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    std::fs::remove_dir_all(root).unwrap();
}

/// What the app relies on when it lets the other workspaces go on.
#[tokio::test(flavor = "multi_thread")]
async fn a_workspace_goes_on_without_being_opened() {
    if std::env::var_os("WEAVR_CORE").is_none() {
        let _ =
            writeln!(std::io::stderr(), "SKIPPED: the test of the other workspaces against a real core; WEAVR_CORE names none");
        return;
    }
    let root = std::env::temp_dir().join(format!("weavr-app-unseen-{}", std::process::id()));
    let folders = ["shop-web", "shop-api"].map(|name| root.join(name));
    folders.iter().for_each(|folder| std::fs::create_dir_all(folder).unwrap());
    let paths = StatePaths::at(&root);
    let _stop = Stop(paths.clone());
    let (link, ends) = Link::pair();
    let mut updates = serve(&tokio::runtime::Handle::current(), paths.clone(), ends);
    let first = until(&mut updates, look).await;
    if first.contract < weavr_app::ui::elsewhere::UNSEEN {
        let _ = writeln!(std::io::stderr(), "SKIPPED: the test of the other workspaces; this core is older");
        return;
    }
    let ask = async |request| link.ask(request).await.unwrap().unwrap();
    let open = |folder: &std::path::PathBuf, go_on, unseen| Request::OpenWorkspace {
        path: folder.clone(),
        cols: 80,
        rows: 24,
        empty: unseen,
        ended: true,
        go_on,
        unseen,
    };
    let mut old = Vec::new();
    for folder in &folders {
        let Response::Workspace { layout, .. } = ask(open(folder, None, false)).await else { panic!("not opened") };
        old.append(&mut weavr_app_model::panes::terminals_in(&layout.tabs[0]));
    }
    idle(&link, old.clone()).await;
    restart(&link, &mut updates).await;

    let listed = async || {
        let Response::Workspaces { workspaces } = ask(Request::ListWorkspaces).await else { panic!("no list") };
        workspaces.into_iter().map(|w| (w.path, w.updated_at_ms, w.tabs)).collect::<Vec<_>>()
    };
    let before = listed().await;
    // A look tells what ended there, and starts nothing.
    let Response::Workspace { sessions, went_on, .. } = ask(open(&folders[0], None, true)).await else { panic!("not told") };
    assert_eq!((sessions[0].id.as_str(), sessions[0].left, went_on.len()), (old[0].as_str(), true, 0));
    let go_on = || open(&folders[0], Some(Vec::new()), true);
    let Response::Workspace { layout, went_on, .. } = ask(go_on()).await else { panic!("not gone on") };
    assert_eq!((went_on.len(), went_on[0].old.as_str(), &went_on[0].refused), (1, old[0].as_str(), &None));
    let new = went_on[0].new.clone().unwrap();
    assert_eq!(weavr_app_model::panes::terminals_in(&layout.tabs[0]), std::slice::from_ref(&new));
    let Response::Workspace { went_on, .. } = ask(go_on()).await else { panic!("not told") };
    assert!(went_on.is_empty(), "nothing goes on twice");
    // Nobody has used it, and no folder becomes a workspace by it.
    assert_eq!(ask(open(&root, Some(Vec::new()), true)).await, Response::NotFound);
    assert_eq!(listed().await, before);
    // The old one is forgotten: a late press on its button is told so.
    let late = Request::StartAgain { session: old[0].clone(), going_on: false, cols: 80, rows: 24 };
    assert_eq!(ask(late).await, Response::NotFound);

    shutdown(&paths).await.unwrap();
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    std::fs::remove_dir_all(root).unwrap();
}

/// The program as the computer starts it when its owner signs in (`session-13`).
fn at_sign_in(root: &std::path::Path) -> Option<i32> {
    let mut program = std::process::Command::new(env!("CARGO_BIN_EXE_weavr-app"));
    program.arg("--service").env("WEAVR_HOME", root);
    let done = weavr_app::mods::outside::run(program, Vec::new(), Duration::from_secs(60), 1 << 16).unwrap();
    assert!(!done.cut, "it did not end");
    done.code
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_3_at_sign_in_one_service_starts_and_no_window() {
    if std::env::var_os("WEAVR_CORE").is_none() {
        let _ = writeln!(std::io::stderr(), "SKIPPED: the test of a start at sign-in against a real core; WEAVR_CORE names none");
        return;
    }
    let root = std::env::temp_dir().join(format!("weavr-app-sign-in-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let paths = StatePaths::at(&root);
    let _stop = Stop(paths.clone());
    assert_eq!(at_sign_in(&root), Some(0));
    assert!(paths.service_alive(), "it goes on when what started it has ended");
    let first = std::fs::read_to_string(&paths.daemon_file).unwrap();
    // The person was faster, or signs in again: the one that runs is left alone.
    assert_eq!(at_sign_in(&root), Some(0));
    assert_eq!(std::fs::read_to_string(&paths.daemon_file).unwrap(), first);
    assert!(!root.join("app.lock").exists() && !root.join("app.json").exists(), "a window was there");

    shutdown(&paths).await.unwrap();
    assert!(paths.wait_until_stopped(Duration::from_secs(20)));
    std::fs::remove_dir_all(root).unwrap();
}
