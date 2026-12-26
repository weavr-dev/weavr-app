//! The service counts this window while it shows who is connected from elsewhere (`remote-2` R-7,
//! R-15): without such a window no teammate can watch. A small service is played at a real endpoint
//! here, for what matters is on which connection something is said, and when that one ends.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, watch};
use weavr_app::link::{LOOK_BESIDE, LOOK_EVERY, LOOK_HIDDEN, Link, Trouble, Update, serve};
use weavr_client::{
    CONTRACT, DaemonFile, PROTOCOL, RemoteStatus, RemoteWatching, Request, Response, StatePaths, read_control, send_control,
};

fn deniz() -> RemoteWatching {
    RemoteWatching {
        grant_id: "grt_1".into(),
        login: "deniz".into(),
        session_id: "ses_1".into(),
        alias: "api".into(),
        types: false,
        since_ms: 0,
        expires_at: "2027-01-01T10:15:00Z".into(),
    }
}

struct Played {
    paths: StatePaths,
    contract: u32,
    /// It takes the window for a program that was started in a session.
    refuses: bool,
    /// What was said on which connection; `None`: that one ended.
    said: Mutex<Vec<(usize, Option<Request>)>>,
    /// It hears what is asked and answers nothing more.
    hangs: watch::Sender<bool>,
    /// A teammate watches a terminal here.
    watched: AtomicBool,
    /// Connections before this one are cut: the service started anew.
    since: watch::Sender<usize>,
    opened: watch::Sender<usize>,
    _lock: std::fs::File,
}

impl Drop for Played {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.paths.root);
    }
}

impl Played {
    fn new(name: &str, contract: u32, refuses: bool) -> Arc<Played> {
        let root = std::env::temp_dir().join(format!("weavr-sign-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let paths = StatePaths::at(&root);
        // As long as this is held, a service runs here.
        let lock = std::fs::File::create(&paths.lock).unwrap();
        lock.lock().unwrap();
        let daemon = DaemonFile {
            endpoint: endpoint(name, &root),
            cookie: "0123".into(),
            pid: std::process::id(),
            daemon_version: "1.0.0".into(),
            protocol: PROTOCOL,
            instance: "1".into(),
        };
        let (hangs, since, opened) = (watch::Sender::new(false), watch::Sender::new(0), watch::Sender::new(0));
        let played = Played {
            paths,
            contract,
            refuses,
            said: Mutex::default(),
            hangs,
            watched: AtomicBool::new(false),
            since,
            opened,
            _lock: lock,
        };
        let played = Arc::new(played);
        listen(played.clone(), daemon.endpoint.clone());
        std::fs::write(&played.paths.daemon_file, serde_json::to_vec(&daemon).unwrap()).unwrap();
        played
    }

    fn take(self: &Arc<Self>, stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static) {
        let mut number = 0;
        self.opened.send_modify(|opened| number = std::mem::replace(opened, *opened + 1));
        let (played, mut since) = (self.clone(), self.since.subscribe());
        tokio::spawn(async move {
            tokio::select! {
                () = played.answer(number, stream) => {}
                _ = since.wait_for(|since| number < *since) => {}
            }
            played.said.lock().unwrap().push((number, None));
        });
    }

    async fn answer(&self, number: usize, mut stream: impl AsyncRead + AsyncWrite + Unpin) {
        while let Ok(request) = read_control::<_, Request>(&mut stream).await {
            let reply = match &request {
                Request::Hello { .. } => {
                    Response::Welcome { daemon_version: "1.0.0".into(), lost: vec![], contract: self.contract }
                }
                Request::ShowsSign if self.refuses => Response::Error { code: "refused_from_session".into() },
                Request::ShowsSign => Response::Counted { windows: 1 },
                Request::RemoteStatus {} => Response::Remote(Box::new(RemoteStatus {
                    watching: self.watched.load(Relaxed).then(deniz).into_iter().collect(),
                    ..RemoteStatus::default()
                })),
                _ => Response::Error { code: "unsupported_request".into() },
            };
            self.said.lock().unwrap().push((number, Some(request)));
            // Whoever counts stays counted; only questions wait.
            let _ = self.hangs.subscribe().wait_for(|hangs| !hangs).await;
            if send_control(&mut stream, &reply).await.is_err() {
                return;
            }
        }
    }

    /// On which connections a window said that it shows the sign, and whether each is still open.
    fn signs(&self) -> Vec<(usize, bool)> {
        let said = self.said.lock().unwrap();
        let signs = said.iter().filter(|(_, r)| *r == Some(Request::ShowsSign));
        signs.map(|(n, _)| (*n, !said.contains(&(*n, None)))).collect()
    }

    /// Waits until `looks` more looks were asked for, with the app hurrying.
    async fn looked(&self, link: &Link, looks: usize) {
        let count = || self.said.lock().unwrap().iter().filter(|(_, r)| *r == Some(Request::RemoteStatus {})).count();
        let enough = count() + looks;
        while count() < enough {
            link.look_now();
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // What comes of the last one.
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    async fn until(&self, what: &str, is: impl Fn(&[(usize, bool)]) -> bool) {
        let waits = async {
            while !is(&self.signs()) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let there = tokio::time::timeout(Duration::from_secs(20), waits).await;
        assert!(there.is_ok(), "{what}: {:?}", self.said.lock().unwrap());
    }
}

#[cfg(windows)]
fn endpoint(name: &str, _: &Path) -> String {
    format!(r"\\.\pipe\weavr-sign-{name}-{}", std::process::id())
}

#[cfg(unix)]
fn endpoint(_: &str, root: &Path) -> String {
    root.join("s").display().to_string()
}

#[cfg(windows)]
fn listen(played: Arc<Played>, endpoint: String) {
    use tokio::net::windows::named_pipe::ServerOptions;
    let mut next = ServerOptions::new().first_pipe_instance(true).create(&endpoint).unwrap();
    tokio::spawn(async move {
        while next.connect().await.is_ok() {
            let stream = std::mem::replace(&mut next, ServerOptions::new().create(&endpoint).unwrap());
            played.take(stream);
        }
    });
}

#[cfg(unix)]
fn listen(played: Arc<Played>, endpoint: String) {
    let listener = tokio::net::UnixListener::bind(endpoint).unwrap();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            played.take(stream);
        }
    });
}

fn app(played: &Played) -> (Link, mpsc::UnboundedReceiver<Update>) {
    let (link, updates, _) = app_that(played);
    (link, updates)
}

/// The app, and whether its window hangs: then it takes nothing that it is told.
fn app_that(played: &Played) -> (Link, mpsc::UnboundedReceiver<Update>, watch::Sender<bool>) {
    let (link, ends) = Link::pair();
    let mut updates = serve(&tokio::runtime::Handle::current(), played.paths.clone(), ends);
    let (heard, out) = mpsc::unbounded_channel();
    let (hangs, mut goes_on) = watch::channel(false);
    let window = link.clone();
    tokio::spawn(async move {
        while let Some(update) = tokio::select! { update = updates.recv() => update, () = heard.closed() => None } {
            let _ = goes_on.wait_for(|hangs| !hangs).await;
            if matches!(update, Update::Look(_)) {
                window.took();
            }
            if heard.send(update).is_err() {
                return;
            }
        }
    });
    (link, out, hangs)
}

/// R-15, AC-6: only after the service said who is there, once, and on a connection on which nothing
/// else is ever said: that would end it.
#[tokio::test(flavor = "multi_thread")]
async fn r_15_a_window_that_is_told_who_is_there_counts_on_a_connection_of_its_own() {
    let played = Played::new("counts", CONTRACT, false);
    let (link, _updates) = app(&played);
    played.until("it counts", |signs| matches!(signs, [(_, true)])).await;
    played.looked(&link, 3).await;
    let signs = played.signs();
    let [(sign, true)] = signs[..] else { panic!("{signs:?}") };
    let said = played.said.lock().unwrap();
    let first = |wanted: Request| said.iter().position(|(_, r)| *r == Some(wanted.clone()));
    assert!(first(Request::RemoteStatus {}) < first(Request::ShowsSign), "{said:?}");
    let on_it: Vec<_> = said.iter().filter(|(n, _)| *n == sign).map(|(_, r)| r).collect();
    assert!(matches!(on_it[..], [Some(Request::Hello { .. }), Some(Request::ShowsSign)]), "{on_it:?}");
}

/// AC-6: a service that does not say who is there would count a window that cannot show the sign.
#[tokio::test(flavor = "multi_thread")]
async fn ac_6_a_window_that_is_not_told_who_is_there_does_not_count() {
    let played = Played::new("older", 11, false);
    let (link, _updates) = app(&played);
    played.looked(&link, 4).await;
    assert_eq!(played.signs(), []);
}

/// R-15: a program that was started in a session is told so. That does not change by asking again.
#[tokio::test(flavor = "multi_thread")]
async fn r_15_a_window_that_may_not_count_asks_once() {
    let played = Played::new("refused", CONTRACT, true);
    let (link, _updates) = app(&played);
    played.until("it asked", |signs| !signs.is_empty()).await;
    played.looked(&link, 4).await;
    let signs = played.signs();
    assert!(matches!(signs[..], [(_, false)]), "{signs:?}");
}

/// R-15: a service that started anew knows of no window until it says so.
#[tokio::test(flavor = "multi_thread")]
async fn r_15_a_window_counts_again_after_a_reconnect() {
    let played = Played::new("anew", CONTRACT, false);
    let (link, mut updates) = app(&played);
    played.until("it counts", |signs| matches!(signs, [(_, true)])).await;
    played.since.send_replace(*played.opened.borrow());
    link.look_now();
    while updates.recv().await.expect("the link goes on") != Update::Down(Trouble::Lost) {}
    link.look_now();
    played.until("again", |signs| matches!(signs, [(_, false), (_, true)])).await;
}

/// R-7: with the window goes its sign, however quiet the service is.
#[tokio::test(flavor = "multi_thread")]
async fn r_7_a_window_that_closes_does_not_count_any_more() {
    let played = Played::new("closes", CONTRACT, false);
    let (link, updates) = app(&played);
    played.until("it counts", |signs| matches!(signs, [(_, true)])).await;
    drop((link, updates));
    played.until("it is gone", |signs| matches!(signs, [(_, false)])).await;
}

/// R-15: what the window shows is old when the service does not answer: it does not stand for a sign
/// then, and does again once it is told.
#[tokio::test(flavor = "multi_thread")]
async fn r_15_a_window_that_is_told_nothing_for_a_while_does_not_count() {
    let played = Played::new("hangs", CONTRACT, false);
    let (link, _updates) = app(&played);
    played.until("it counts", |signs| matches!(signs, [(_, true)])).await;
    played.hangs.send_replace(true);
    link.look_now();
    played.until("it does not count", |signs| matches!(signs, [(_, false)])).await;
    played.hangs.send_replace(false);
    played.until("again", |signs| matches!(signs, [(_, false), (_, true)])).await;
}

/// R-7, R-15: nobody sees the sign of a window that is minimised or on another desktop. It says so
/// at once and not with the next look, and counts again as soon as it is seen.
#[tokio::test(flavor = "multi_thread")]
async fn r_7_a_window_that_nobody_sees_does_not_count() {
    let played = Played::new("hidden", CONTRACT, false);
    let (link, _updates) = app(&played);
    link.look_every(LOOK_BESIDE);
    played.until("it counts beside another window", |signs| matches!(signs, [(_, true)])).await;
    let start = std::time::Instant::now();
    link.look_every(LOOK_HIDDEN);
    played.until("it does not count", |signs| matches!(signs, [(_, false)])).await;
    assert!(start.elapsed() < LOOK_BESIDE / 2, "{:?}", start.elapsed());
    played.looked(&link, 3).await;
    assert_eq!(played.signs().len(), 1, "nor does it say so again");
    link.look_every(LOOK_EVERY);
    played.until("again", |signs| matches!(signs, [(_, false), (_, true)])).await;
}

/// R-7, R-15: a window that hangs goes on showing what it showed last, whoever comes. A quiet one is
/// asked for nothing: only while something is shared live does it have to answer.
#[tokio::test(flavor = "multi_thread")]
async fn r_7_a_window_that_hangs_does_not_count() {
    let played = Played::new("frozen", CONTRACT, false);
    let (link, mut updates, hangs) = app_that(&played);
    played.until("it counts", |signs| matches!(signs, [(_, true)])).await;
    played.looked(&link, 4).await;
    let mut told = 0;
    while updates.try_recv().is_ok() {
        told += 1;
    }
    played.looked(&link, 10).await;
    assert!(updates.try_recv().is_err(), "after {told} a quiet service wakes nobody");

    played.watched.store(true, Relaxed);
    played.looked(&link, 10).await;
    let mut told = 0;
    while updates.try_recv().is_ok() {
        told += 1;
    }
    assert!(told > 5, "{told}");
    hangs.send_replace(true);
    played.until("it does not count", |signs| matches!(signs, [(_, false)])).await;
    hangs.send_replace(false);
    played.until("again", |signs| matches!(signs, [(_, false), (_, true)])).await;
}
