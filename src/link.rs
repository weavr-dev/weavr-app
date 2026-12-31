//! The app's side of the local channel. The calls need a Tokio reactor and the interface has an
//! executor of its own, so everything here runs on a small runtime; the interface sees only
//! channels and shared screens. In tests the other ends of the channels are the service.
use std::collections::HashMap;
use std::num::NonZeroU16;
use std::path::Path;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use weavr_client::{
    Account, AttachEvent, ConnectError, Connection, Held, LinkState, QuestionView, RemoteStatus, Request, Response, SessionView,
    StageView, StatePaths, TalkList, WorkspaceView, connect, connect_or_start, held_grants, load_account,
};
use weavr_types::{ApprovalMode, Continues};

/// Lines kept above the screen of a terminal.
pub const HISTORY: usize = 10_000;
/// How often the service is asked how things are.
pub const LOOK_EVERY: Duration = Duration::from_secs(1);
/// So often when the window is in sight but another one is in use.
pub const LOOK_BESIDE: Duration = Duration::from_secs(2);
/// So often when the window is minimised or on another desktop: only a notification can come of it.
/// Such a window shows nobody who is there, so the service does not count it (`remote-2` R-7).
pub const LOOK_HIDDEN: Duration = Duration::from_secs(5);
/// How often a lost service is looked for.
pub const RETRY_EVERY: Duration = Duration::from_secs(4);
/// After so long without an answer nobody knows whether what the window shows still holds. After as
/// long without a sign of life the window hangs.
const TOLD_WITHIN: Duration = Duration::from_secs(5);
/// From this contract on the service says which teammate is there, so that a window can show it.
pub const SAYS_WHO: u32 = 12;
/// From this contract on it is told that this window goes by what a message may start, and shows what a
/// room has to say about computers (`conversation-10`, 4.4).
pub const TELLS_SEALED: u32 = 23;

/// What the app shows, as one look found it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub sessions: Vec<SessionView>,
    pub workspaces: Vec<WorkspaceView>,
    /// `None` if the service does not know the request, here and below.
    pub agents: Option<Vec<StageView>>,
    pub questions: Option<Vec<QuestionView>>,
    /// What this person asked teammates.
    pub asked: Option<Value>,
    pub remote: Option<RemoteStatus>,
    pub link: Option<LinkState>,
    /// `None`: local use (WR-PRD-01).
    pub account: Option<Account>,
    /// What this computer shares.
    pub shares: Vec<Held>,
    /// What people of the teams wrote; `None`: the service does not know such messages.
    pub talk: Option<TalkList>,
    /// What the owner approves of each, by its id. The service leaves that out of the list, which
    /// earlier apps read too.
    pub approvals: HashMap<String, ApprovalMode>,
    /// The running service may lack something this app asks for.
    pub older: bool,
    /// What it can be asked, as a number (`weavr_client::CONTRACT`).
    pub contract: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The program of the service was not found next to the app.
    NoCore,
    /// It was started and did not answer.
    NotStarted(String),
    /// It speaks another version of the local protocol.
    Incompatible(String),
    /// It answered before and does not any more.
    Lost,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    Starting,
    Down(Trouble),
    Look(Box<Look>),
}

/// A request and where its answer goes.
pub type Ask = (Request, oneshot::Sender<Result<Response, String>>);

/// What a view sends to its terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Send {
    Input(Vec<u8>),
    Resize(u16, u16),
}

pub type Parser = vt100::Parser<Fallen>;

/// Counts the rows that fall off the top of a history, and hears what a program asks about colours.
#[derive(Default)]
pub struct Fallen {
    rows: Arc<AtomicUsize>,
    asked: Vec<Asked>,
    /// The program wants to hear when the colours change.
    follows: bool,
}

#[derive(Debug, Clone, Copy)]
enum Asked {
    Text,
    Behind,
    Dark,
}

impl vt100::Callbacks for Fallen {
    fn on_scroll(&mut self, _: vt100::capture::RowContents<'_>, alternate_screen: bool) {
        if !alternate_screen {
            self.rows.fetch_add(1, Relaxed);
        }
    }

    fn unhandled_osc(&mut self, _: &mut vt100::Screen, params: &[&[u8]]) {
        match params {
            [b"10", b"?"] => self.asked.push(Asked::Text),
            [b"11", b"?"] => self.asked.push(Asked::Behind),
            _ => {}
        }
    }

    fn unhandled_csi(&mut self, _: &mut vt100::Screen, i1: Option<u8>, _: Option<u8>, params: &[&[u16]], c: char) {
        let has = |mode: u16| i1 == Some(b'?') && params.contains(&[mode].as_slice());
        match c {
            'h' | 'l' if has(2031) => self.follows = c == 'h',
            'n' if has(996) => self.asked.push(Asked::Dark),
            _ => {}
        }
    }
}

/// The colours of the terminals, for programs that ask which ones they are drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colours {
    pub text: u32,
    pub behind: u32,
    pub dark: bool,
}

impl Colours {
    fn answer(self, asked: Asked) -> String {
        let written = |n: u8, colour: u32| {
            let [_, r, g, b] = colour.to_be_bytes();
            format!("\x1b]{n};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}\x1b\\")
        };
        match asked {
            Asked::Text => written(10, self.text),
            Asked::Behind => written(11, self.behind),
            Asked::Dark => format!("\x1b[?997;{}n", if self.dark { 1 } else { 2 }),
        }
    }

    /// What a program that follows them is told when they changed.
    pub fn told(self) -> Vec<u8> {
        self.answer(Asked::Dark).into_bytes()
    }
}

/// A terminal's screen, written by the runtime and read by the interface.
pub struct Screen {
    parser: Mutex<Parser>,
    /// A repaint was asked for and has not been drawn: much output asks only once a frame.
    asked: AtomicBool,
    /// The service cut the view, or the program ended.
    pub ended: Mutex<Option<End>>,
    /// Somebody searches it: the view stays on its text, and rows that fall off are counted.
    followed: AtomicBool,
    /// The view stays where it is, also at the end.
    held: AtomicBool,
    /// Rows that fell off the top of the history.
    gone: Arc<AtomicUsize>,
    /// Another number whenever its text may be another.
    version: AtomicUsize,
    /// Whether the conversation of the agent that ended here goes on, once the service said so.
    pub continues: Mutex<Option<Continues>>,
    /// The service has no screen of it.
    lost: AtomicBool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Exited(Option<i32>),
    CutOff,
}

impl Screen {
    pub fn new() -> Arc<Screen> {
        Screen::sized(80, 24, HISTORY)
    }

    pub fn sized(cols: u16, rows: u16, history: usize) -> Arc<Screen> {
        let gone = Arc::<AtomicUsize>::default();
        let fallen = Fallen { rows: gone.clone(), ..Fallen::default() };
        Arc::new(Screen {
            parser: Mutex::new(Parser::new_with_callbacks(cells(rows), cells(cols), history, fallen)),
            asked: AtomicBool::new(false),
            ended: Mutex::new(None),
            followed: AtomicBool::new(false),
            held: AtomicBool::new(false),
            gone,
            version: AtomicUsize::new(0),
            continues: Mutex::new(None),
            lost: AtomicBool::new(false),
        })
    }

    /// Whether the last screen of what ended is gone: the service has it only in its memory. An
    /// empty screen that is there comes with the bytes that clear it.
    pub fn lost(&self) -> bool {
        self.lost.load(Relaxed)
    }

    pub fn parser(&self) -> MutexGuard<'_, Parser> {
        self.parser.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn follow(&self, on: bool) {
        self.followed.store(on, Relaxed);
        self.hold(on);
    }

    /// Whether output leaves the view on its text, or the newest line stays in sight.
    pub fn hold(&self, on: bool) {
        self.held.store(on, Relaxed);
    }

    /// How many rows fell off the top of the history up to now, so the number of its oldest one.
    pub fn gone(&self) -> usize {
        self.gone.load(Relaxed)
    }

    pub fn version(&self) -> usize {
        self.version.load(Relaxed)
    }

    pub fn changed(&self) {
        self.version.fetch_add(1, Relaxed);
    }

    /// Output of the program. A view that was scrolled up stays on its text by itself; one that
    /// is followed does so at the end, too.
    pub fn feed(&self, bytes: &[u8]) {
        let mut parser = self.parser();
        self.changed();
        let screen = parser.screen();
        let (program, up) = (screen.alternate_screen(), screen.scrollback());
        let before = self.gone() + screen.scrollback_len();
        parser.process(bytes);
        let screen = parser.screen_mut();
        let followed = self.followed.load(Relaxed);
        if screen.alternate_screen() != program {
            // Another screen, with a history of its own.
            return if followed {
                screen.set_scrollback(0)
            };
        }
        let after = self.gone() + screen.scrollback_len();
        if after < before && !program {
            // The terminal was reset, and nobody heard of the rows.
            self.gone.fetch_add(before - after, Relaxed);
        }
        if !followed {
            return;
        }
        let moved = after.saturating_sub(before);
        let at_the_end = up == 0 && !self.held.load(Relaxed);
        screen.set_scrollback(if at_the_end { 0 } else { up + moved });
    }

    /// What the program asked about colours since the last call, answered. Windows' console answers by
    /// itself and would take ours for keys.
    pub fn answers(&self, colours: Option<Colours>) -> Vec<u8> {
        let asked = std::mem::take(&mut self.parser().callbacks_mut().asked);
        let colours = colours.filter(|_| !cfg!(windows));
        colours.map(|colours| asked.into_iter().map(|one| colours.answer(one)).collect::<String>()).unwrap_or_default().into()
    }

    /// Whether its program wants to hear when the colours change.
    pub fn follows_colours(&self) -> bool {
        !cfg!(windows) && self.parser().callbacks().follows
    }

    /// The whole screen as the service has it, after output that did not reach this view. The
    /// lines above it stay: this comes without a history except for the first time.
    pub fn redraw(&self, bytes: &[u8]) {
        let mut parser = self.parser();
        self.changed();
        self.lost.store(bytes.is_empty(), Relaxed);
        parser.process(b"\x1b[2J\x1b[H");
        parser.process(bytes);
    }

    /// Call it before reading the screen for a frame.
    pub fn drawn(&self) {
        self.asked.store(false, Relaxed);
    }

    pub fn end(&self) -> Option<End> {
        *self.ended.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn cells(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n).unwrap_or(NonZeroU16::MIN)
}

/// One attached view.
pub struct Attachment {
    pub screen: Arc<Screen>,
    pub send: mpsc::UnboundedSender<Send>,
    /// Something changed on the screen.
    pub dirty: mpsc::UnboundedReceiver<()>,
}

/// What asks the runtime to attach a view.
pub struct Attach {
    pub id: String,
    pub screen: Arc<Screen>,
    pub from_view: mpsc::UnboundedReceiver<Send>,
    pub dirty: mpsc::UnboundedSender<()>,
    pub colours: Arc<Mutex<Option<Colours>>>,
}

/// The interface's ends of the channels.
#[derive(Clone)]
pub struct Link {
    asks: mpsc::UnboundedSender<Ask>,
    attaches: mpsc::UnboundedSender<Attach>,
    wake: mpsc::UnboundedSender<bool>,
    pace: Arc<AtomicU64>,
    taken: Arc<AtomicU64>,
    colours: Arc<Mutex<Option<Colours>>>,
}

/// The service's ends.
pub struct Ends {
    pub asks: mpsc::UnboundedReceiver<Ask>,
    pub attaches: mpsc::UnboundedReceiver<Attach>,
    /// Look now; whether the service may be started for it.
    pub wake: mpsc::UnboundedReceiver<bool>,
    /// Milliseconds between two looks.
    pub pace: Arc<AtomicU64>,
    /// How many looks the window has taken so far.
    pub taken: Arc<AtomicU64>,
}

impl Link {
    pub fn pair() -> (Link, Ends) {
        let (asks, asks_rx) = mpsc::unbounded_channel();
        let (attaches, attaches_rx) = mpsc::unbounded_channel();
        let (wake, wake_rx) = mpsc::unbounded_channel();
        let pace = Arc::new(AtomicU64::new(LOOK_EVERY.as_millis() as u64));
        let taken = Arc::new(AtomicU64::new(0));
        let link = Link { asks, attaches, wake, pace: pace.clone(), taken: taken.clone(), colours: Arc::default() };
        (link, Ends { asks: asks_rx, attaches: attaches_rx, wake: wake_rx, pace, taken })
    }

    /// Sends a request; the answer arrives in the receiver, in the order of asking.
    pub fn ask(&self, request: Request) -> oneshot::Receiver<Result<Response, String>> {
        let (tx, rx) = oneshot::channel();
        let _ = self.asks.send((request, tx));
        rx
    }

    pub fn attach(&self, id: &str) -> Attachment {
        let screen = Screen::new();
        let (send, from_view) = mpsc::unbounded_channel();
        let (dirty_tx, dirty) = mpsc::unbounded_channel();
        let colours = self.colours.clone();
        let _ = self.attaches.send(Attach { id: id.to_owned(), screen: screen.clone(), from_view, dirty: dirty_tx, colours });
        Attachment { screen, send, dirty }
    }

    /// From now on programs that ask hear of these; whether they are others than before.
    pub fn show_colours(&self, colours: Colours) -> bool {
        let mut shown = self.colours.lock().unwrap_or_else(PoisonError::into_inner);
        shown.replace(colours) != Some(colours)
    }

    /// Looks now instead of at the next second; starts the service if it is not there.
    pub fn look_now(&self) {
        let _ = self.wake.send(true);
    }

    /// How often the service is asked how things are. More often than before: from now on. A window
    /// that is hidden from now on stops counting now, too.
    pub fn look_every(&self, pace: Duration) {
        let pace = pace.as_millis() as u64;
        let before = self.pace.swap(pace, Relaxed);
        if before > pace || is_hidden(pace) && !is_hidden(before) {
            let _ = self.wake.send(false);
        }
    }

    /// The window has taken one more look, and draws what is in it.
    pub fn took(&self) {
        self.taken.fetch_add(1, Relaxed);
    }
}

fn is_hidden(pace: u64) -> bool {
    pace >= LOOK_HIDDEN.as_millis() as u64
}

/// Serves the interface until it is gone. Returns at once.
pub fn serve(runtime: &Handle, paths: StatePaths, ends: Ends) -> mpsc::UnboundedReceiver<Update> {
    let (updates, out) = mpsc::unbounded_channel();
    let Ends { mut asks, mut attaches, wake, pace, taken } = ends;
    let times = Arc::new(AtomicU64::new(0));
    let window = Taken { taken, ..Taken::default() };
    runtime.spawn(watch(paths.clone(), (wake, pace), (updates, window), times.clone()));
    let (far, far_asks) = mpsc::unbounded_channel();
    let (near, near_asks) = mpsc::unbounded_channel();
    runtime.spawn(answer_all(paths.clone(), near_asks, times.clone()));
    runtime.spawn(answer_all(paths.clone(), far_asks, times.clone()));
    let (used, used_asks) = mpsc::unbounded_channel();
    runtime.spawn(answer_all(paths.clone(), used_asks, times.clone()));
    let (updating, update_asks) = mpsc::unbounded_channel();
    runtime.spawn(answer_all(paths.clone(), update_asks, times));
    let own = paths.clone();
    runtime.spawn(async move {
        while let Some(ask) = asks.recv().await {
            let line = match &ask.0 {
                // As long as a download takes: not even the team waits for that.
                Request::UpdateStatus { .. } | Request::UpdateNow | Request::UpdateAutomatic { .. } => &updating,
                // It waits for news, for each chat; and an agent takes a while to become one.
                Request::ChatRead { .. } | Request::ChatOpen { .. } | Request::ChatClose { .. } => {
                    let paths = own.clone();
                    tokio::spawn(async move {
                        let (request, reply) = ask;
                        let _ = reply.send(answer(&paths, &mut None, request).await);
                    });
                    continue;
                }
                // As long as the tools need to answer.
                Request::Usage { .. } => &used,
                far_one if goes_far(far_one) => &far,
                _ => &near,
            };
            let _ = line.send(ask);
        }
    });
    let handle = runtime.clone();
    runtime.spawn(async move {
        while let Some(attach) = attaches.recv().await {
            handle.spawn(show(paths.clone(), attach));
        }
    });
    out
}

/// Requests for which the service asks its server. They can take a minute, and nothing local
/// waits for them: they have a connection of their own.
fn goes_far(request: &Request) -> bool {
    use Request::*;
    matches!(
        request,
        LoginStart { .. }
            | LoginWait { .. }
            | Logout
            | AccountUse { .. }
            | AccountAdd { .. }
            | AccountRemove { .. }
            | AccountCheck
            | Devices
            | DeviceFind { .. }
            | DeviceRename { .. }
            | DeviceRemove { .. }
            | CodeEnter { .. }
            | Teams
            | TeamFind { .. }
            | TeamMembers { .. }
            | TeamInvites { .. }
            | TeamSessions
            | TeamCreate { .. }
            | TeamUse { .. }
            | TeamJoin { .. }
            | TeamInvite { .. }
            | TeamUninvite { .. }
            | TeamRole { .. }
            | TeamRemove { .. }
            | TeamLeave { .. }
            | TeamTransfer { .. }
            | TeamRename { .. }
            | TeamDelete { .. }
            | Grants
            | Grant { .. }
            | Revoke { .. }
            | RevokeSession { .. }
            | AskRemote { .. }
            | CancelRequest { .. }
            | InboxAccept { .. }
            | InboxDecline { .. }
            | InboxRelease { .. }
            | InboxDiscard { .. }
    )
}

async fn answer_all(paths: StatePaths, mut asks: mpsc::UnboundedReceiver<Ask>, times: Arc<AtomicU64>) {
    let mut open = None;
    let mut of = 0;
    while let Some((request, reply)) = asks.recv().await {
        // A connection to the service of an earlier time is not worth trying.
        let now = times.load(Relaxed);
        if std::mem::replace(&mut of, now) != now {
            open = None;
        }
        let _ = reply.send(answer(&paths, &mut open, request).await);
    }
}

async fn answer(paths: &StatePaths, open: &mut Option<Connection>, request: Request) -> Result<Response, String> {
    if open.is_none() {
        *open = Some(connect(paths).await.map_err(|e| e.to_string())?);
    }
    let Some(conn) = open else { return Err(String::new()) };
    // Not sent again after an error: the service may have done it already.
    let reply = conn.call(request).await;
    if reply.is_err() {
        *open = None;
    }
    reply.map_err(|e| e.to_string())
}

/// Starts the service as the window does, and waits until it answers. One that runs is left alone,
/// whatever its version.
pub fn start_service(paths: &StatePaths, program: &Path) -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    match runtime.block_on(connect_or_start(paths, program)) {
        Ok(_) | Err(ConnectError::Incompatible { .. }) => Ok(()),
        Err(e) => Err(std::io::Error::other(e.to_string())),
    }
}

async fn start(paths: &StatePaths) -> Result<Connection, Trouble> {
    let app = std::env::current_exe().map_err(|e| Trouble::NotStarted(e.to_string()))?;
    connect_or_start(paths, &app).await.map_err(trouble)
}

fn trouble(e: ConnectError) -> Trouble {
    match e {
        ConnectError::Incompatible { daemon_version } => Trouble::Incompatible(daemon_version),
        ConnectError::ServiceMissing => Trouble::NoCore,
        other => Trouble::NotStarted(other.to_string()),
    }
}

/// Which looks the interface hears about: a change, and it again as often as the watch of the
/// agents wants to see it before it believes it; a quiet service wakes nobody after that.
#[derive(Default)]
struct Told {
    last: Option<Look>,
    times: u8,
}

impl Told {
    fn is_news(&mut self, look: &Look) -> bool {
        if self.last.as_ref() != Some(look) {
            self.last = Some(look.clone());
            self.times = 0;
        }
        self.times = self.times.saturating_add(1);
        self.times <= weavr_app_model::watch::SURE
    }
}

/// Whether the window still takes what it is told.
#[derive(Default)]
struct Taken {
    told: u64,
    taken: Arc<AtomicU64>,
    /// Since when it has not taken all of it.
    waits: Option<Instant>,
}

impl Taken {
    fn all(&self) -> bool {
        self.taken.load(Relaxed) >= self.told
    }

    fn hangs(&mut self) -> bool {
        self.waits = if self.all() { None } else { self.waits.or_else(|| Some(Instant::now())) };
        self.waits.is_some_and(|since| since.elapsed() >= TOLD_WITHIN)
    }
}

/// This window, as the service counts it: nobody watches a terminal without a window that shows it
/// (`remote-2` R-7, R-15). It says so on a connection of its own, for it counts until that one ends,
/// and anything else said on it ends it.
#[derive(Default)]
enum Sign {
    #[default]
    Unsaid,
    /// As long as this one is open.
    Counts { _open: Connection },
    /// The service said no, as it does to what was started from a session.
    Refused,
}

fn is_shared_live(look: &Look) -> bool {
    look.remote.as_ref().is_some_and(|remote| !remote.watching.is_empty() || remote.shared.iter().any(|one| !one.ended))
}

impl Sign {
    /// The window was just told who is there, and shows it.
    async fn is_shown(&mut self, paths: &StatePaths) {
        if !matches!(self, Sign::Unsaid) {
            return;
        }
        let Ok(mut conn) = connect(paths).await else { return };
        *self = match conn.call(Request::ShowsSign).await {
            Ok(Response::Counted { .. }) => Sign::Counts { _open: conn },
            Ok(_) => Sign::Refused,
            Err(_) => Sign::Unsaid,
        };
    }

    fn is_old(&mut self) {
        if matches!(self, Sign::Counts { .. }) {
            *self = Sign::Unsaid;
        }
    }
}

async fn watch(
    paths: StatePaths,
    (mut wake, pace): (mpsc::UnboundedReceiver<bool>, Arc<AtomicU64>),
    (updates, mut window): (mpsc::UnboundedSender<Update>, Taken),
    times: Arc<AtomicU64>,
) {
    let mut may_start = true;
    let mut was_up = false;
    let mut told = Told::default();
    let mut unknown = Unknown::default();
    loop {
        // A service that was stopped on purpose is not started again behind its owner's back:
        // only at the beginning, and when the person asks.
        let opened = if std::mem::take(&mut may_start) {
            let _ = updates.send(Update::Starting);
            start(&paths).await
        } else {
            connect(&paths).await.map_err(|e| match e {
                ConnectError::Incompatible { .. } => trouble(e),
                _ if was_up => Trouble::Lost,
                other => trouble(other),
            })
        };
        match opened {
            Ok(mut conn) => {
                was_up = true;
                times.fetch_add(1, Relaxed);
                let mut sign = Sign::default();
                loop {
                    let mut looking = pin!(look(&paths, &mut conn, &mut unknown));
                    let looked = match tokio::time::timeout(TOLD_WITHIN, &mut looking).await {
                        Ok(looked) => looked,
                        Err(_) => {
                            sign.is_old();
                            looking.await
                        }
                    };
                    let Ok(look) = looked else { break };
                    let says_who = look.contract >= SAYS_WHO && look.remote.is_some();
                    let news = told.is_news(&look);
                    let hangs = window.hangs();
                    // While something is shared live the window has to show that it is alive. One that
                    // hangs gets no more until it has taken what it was told.
                    if news || is_shared_live(&look) && window.all() {
                        window.told += 1;
                        if updates.send(Update::Look(Box::new(look))).is_err() {
                            return;
                        }
                    }
                    match says_who && !hangs && !is_hidden(pace.load(Relaxed)) {
                        true => drop(tokio::time::timeout(TOLD_WITHIN, sign.is_shown(&paths)).await),
                        false => sign.is_old(),
                    }
                    // What has just changed is looked at again soon, however hidden the window
                    // is: nobody is told of it before a second look agrees.
                    let pace = if news { LOOK_EVERY } else { Duration::from_millis(pace.load(Relaxed)) };
                    if let Ok(None) = tokio::time::timeout(pace, wake.recv()).await {
                        return;
                    }
                }
                told = Told::default();
                unknown = Unknown::default();
                if updates.send(Update::Down(Trouble::Lost)).is_err() {
                    return;
                }
            }
            Err(trouble) => {
                if updates.send(Update::Down(trouble)).is_err() {
                    return;
                }
            }
        }
        match tokio::time::timeout(RETRY_EVERY, wake.recv()).await {
            Ok(Some(start)) => may_start = start,
            Ok(None) => return,
            Err(_) => {}
        }
    }
}

/// Requests an older service does not know; they are not asked again.
#[derive(Default)]
struct Unknown {
    /// How many wordings of the request it does not know.
    agents: usize,
    questions: usize,
    remote: bool,
    shares: bool,
    talk: bool,
    /// The messages of the last look: they come only when they changed.
    messages: Option<TalkList>,
}

/// What the service leaves out because nothing changed, from the look before.
fn with_what_is_known(mut news: TalkList, before: Option<TalkList>) -> TalkList {
    if let (None, Some(before)) = (&news.messages, before) {
        news = TalkList { revision: news.revision, carried: news.carried, ..before };
    }
    news
}

fn is_unknown(reply: &Response) -> bool {
    matches!(reply, Response::Error { code } if code == "invalid_request" || code == "unsupported_request")
}

/// Asks in the words of now, and an older service in those of before.
async fn watched<T: serde::de::DeserializeOwned>(
    conn: &mut Connection,
    unknown: &mut usize,
    words: [Request; 2],
    typed: fn(Response) -> Option<Vec<T>>,
) -> Result<Option<Vec<T>>, ConnectError> {
    for request in words.into_iter().skip(*unknown) {
        match conn.call(request).await? {
            reply if is_unknown(&reply) => *unknown += 1,
            Response::Json { value: Value::Array(list) } => {
                return Ok(Some(list.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()));
            }
            reply => return Ok(typed(reply)),
        }
    }
    Ok(None)
}

async fn look(paths: &StatePaths, conn: &mut Connection, unknown: &mut Unknown) -> Result<Look, ConnectError> {
    let mut look = Look { older: conn.is_older(), contract: conn.contract, ..Look::default() };
    if let Response::Sessions { sessions } = conn.call(Request::ListSessions).await? {
        look.sessions = sessions;
    }
    if let Response::Workspaces { workspaces } = conn.call(Request::ListWorkspaces).await? {
        look.workspaces = workspaces;
    }
    look.agents = watched(conn, &mut unknown.agents, [Request::Stages, Request::AgentStages], |reply| match reply {
        Response::Stages { stages } => Some(stages),
        _ => None,
    })
    .await?;
    look.questions = watched(conn, &mut unknown.questions, [Request::Questions, Request::OpenQuestions], |reply| match reply {
        Response::Questions { questions } => Some(questions),
        _ => None,
    })
    .await?;
    if !unknown.remote {
        let reply = conn.call(Request::RemoteStatus {}).await?;
        unknown.remote = is_unknown(&reply);
        if let Response::Remote(status) = reply {
            look.remote = Some(*status);
        }
    }
    if let Response::Link { state } = conn.call(Request::LinkStatus).await? {
        look.link = Some(state);
    }
    look.account = load_account(paths);
    if look.account.is_some()
        && let Response::Json { value } = conn.call(Request::Conversations).await?
    {
        look.asked = Some(value);
    }
    if look.account.is_some() && !unknown.talk {
        let known = unknown.messages.as_ref().map(|t| t.revision);
        let sealed = conn.contract >= TELLS_SEALED;
        let reply = conn.call(Request::Talk { known, sealed }).await?;
        unknown.talk = is_unknown(&reply);
        if let Response::Talk(news) = reply {
            unknown.messages = Some(with_what_is_known(*news, unknown.messages.take()));
        }
    }
    look.talk.clone_from(&unknown.messages);
    if look.account.is_none() {
        (look.talk, unknown.messages) = (None, None);
    }
    if !unknown.shares {
        let reply = conn.call(Request::SharesHere).await?;
        unknown.shares = is_unknown(&reply);
        if let Response::Shares { shares } = reply {
            look.shares = shares;
        }
    }
    if unknown.shares {
        // The same list as an older service wrote it: a share never goes unmarked.
        look.shares = held_grants(paths);
    }
    let kept = held_grants(paths);
    look.approvals = kept.into_iter().map(|g| (g.id, g.approval_mode)).collect();
    Ok(look)
}

/// Shows one terminal until its view or its program is gone.
async fn show(paths: StatePaths, attach: Attach) {
    let screen = attach.screen.clone();
    let dirty = attach.dirty.clone();
    let end = stream(paths, attach).await.unwrap_or(End::CutOff);
    *screen.ended.lock().unwrap_or_else(PoisonError::into_inner) = Some(end);
    let _ = dirty.send(());
}

async fn stream(paths: StatePaths, attach: Attach) -> Result<End, Box<dyn std::error::Error + std::marker::Send + Sync>> {
    let Attach { id, screen, mut from_view, dirty, colours } = attach;
    // Attaching gives the terminal the size of the view, so wait for the first layout to tell
    // the real one: a made-up size would make its program draw everything anew.
    let (cols, rows) = loop {
        match from_view.recv().await {
            Some(Send::Resize(cols, rows)) => break (cols, rows),
            Some(Send::Input(_)) => {}
            None => return Ok(End::CutOff),
        }
    };
    let (_, mut reader, mut writer) = connect(&paths).await?.attach(&id, cols, rows).await?.into_split();
    // Reading must not be interrupted halfway, so writing has a task of its own. It ends with
    // the view, and closes the connection.
    let (answers, mut answered) = mpsc::unbounded_channel();
    let writing = tokio::spawn(async move {
        loop {
            let message = tokio::select! {
                message = from_view.recv() => message,
                Some(bytes) = answered.recv() => Some(Send::Input(bytes)),
            };
            let Some(message) = message else { return };
            let sent = match message {
                Send::Input(bytes) => writer.send_input(&bytes).await,
                Send::Resize(cols, rows) => writer.resize(cols, rows).await,
            };
            if sent.is_err() {
                return;
            }
        }
    });
    let end = loop {
        if writing.is_finished() {
            break End::CutOff;
        }
        match reader.next_event().await? {
            AttachEvent::Snapshot(bytes) => {
                screen.redraw(&bytes);
            }
            AttachEvent::Output(bytes) => {
                screen.feed(&bytes);
                let answer = screen.answers(*colours.lock().unwrap_or_else(PoisonError::into_inner));
                if !answer.is_empty() {
                    let _ = answers.send(answer);
                }
            }
            AttachEvent::Resized { cols, rows, .. } => screen.parser().set_size(cells(rows), cells(cols)),
            AttachEvent::Ended { exit_code, continues } => {
                *screen.continues.lock().unwrap_or_else(PoisonError::into_inner) = continues;
                break End::Exited(exit_code);
            }
        }
        if !screen.asked.swap(true, Relaxed) && dirty.send(()).is_err() {
            break End::CutOff;
        }
    };
    writing.abort();
    Ok(end)
}

#[cfg(test)]
mod tests {
    use weavr_client::{LineCase, ShownCommands, TalkLine};

    use super::*;

    /// `conversation-5` G-3: the names of commands come with the messages, and both only when
    /// something changed.
    #[test]
    fn a_look_at_which_nothing_changed_keeps_messages_and_names() {
        let list = |messages, commands| TalkList {
            revision: 7,
            carried: Some(true),
            messages,
            commands,
            lines: None,
            own_logins: Vec::new(),
        };
        let shown = vec![ShownCommands { account: "acc_elif".into(), names: vec!["review".into()] }];
        let mert = TalkLine {
            case: LineCase::NewPerson,
            at_ms: 7,
            room: Some("team_1".into()),
            account: Some("acc_mert".into()),
            login: Some("mert".into()),
            device: None,
            computer: None,
            other: None,
        };
        let own_logins = vec!["can-before".into()];
        let first = TalkList { lines: Some(vec![mert]), own_logins, ..list(Some(Vec::new()), Some(shown)) };
        assert_eq!(with_what_is_known(list(None, None), Some(first.clone())), first);
        // Told anew, also that nobody shows one any more, or by an older service.
        for commands in [Some(Vec::new()), None] {
            let news = list(Some(Vec::new()), commands);
            assert_eq!(with_what_is_known(news.clone(), Some(first.clone())), news);
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn a_program_hears_which_colours_it_is_drawn_on() {
        let light = Colours { text: 0x1c1f1c, behind: 0xfaf8f2, dark: false };
        let screen = Screen::new();
        screen.feed(b"\x1b[?2031h\x1b]10;?\x07\x1b]11;?\x1b\\\x1b[?996n");
        let all = "\x1b]10;rgb:1c1c/1f1f/1c1c\x1b\\\x1b]11;rgb:fafa/f8f8/f2f2\x1b\\\x1b[?997;2n";
        assert_eq!(screen.answers(Some(light)), all.as_bytes());
        assert!(screen.answers(Some(light)).is_empty(), "once");
        assert!(screen.follows_colours());
        // One that sets a colour asks nothing, and neither does another mode.
        screen.feed(b"\x1b]11;#000000\x07\x1b[?2031l\x1b[?2026h\x1b[6n");
        assert!(screen.answers(Some(light)).is_empty() && !screen.follows_colours());
    }

    /// Every line of the terminal that is not empty, the oldest first.
    fn all_lines(screen: &Screen) -> Vec<String> {
        let mut parser = screen.parser();
        let screen = parser.screen_mut();
        let mut all = Vec::new();
        for up in (1..=screen.scrollback_len()).rev() {
            screen.set_scrollback(up);
            all.extend(screen.rows(0, 80).next());
        }
        screen.set_scrollback(0);
        all.extend(screen.rows(0, 80));
        all.retain(|row| !row.is_empty());
        all
    }

    fn printed(lines: std::ops::RangeInclusive<u32>) -> String {
        lines.map(|n| format!("line {n}\r\n")).collect()
    }

    /// After a browser changed the size: the same screen again. No line is lost or there twice.
    #[test]
    fn a_redraw_of_the_same_screen_changes_nothing() {
        let screen = Screen::new();
        screen.feed(printed(1..=60).as_bytes());
        let now = screen.parser().screen().contents_formatted();
        screen.redraw(now.as_bytes());
        screen.feed(b"line 61\r\n");
        assert_eq!(all_lines(&screen), (1..=61).map(|n| format!("line {n}")).collect::<Vec<_>>());
    }

    /// After a view was left out of some output, the redraw brings the screen alone. The history
    /// stays; the page that was in sight and what followed it are missing, as in the terminal
    /// interface. The app cannot know which of them the service still has.
    #[test]
    fn a_redraw_after_missed_output_keeps_the_history() {
        let screen = Screen::new();
        screen.feed(printed(1..=60).as_bytes());
        let above = screen.parser().screen().scrollback_len();
        let service = Screen::new();
        service.feed(printed(1..=200).as_bytes());
        let mut now = "\x1b[?1049l\x1b[H\x1b[J".to_owned();
        now.push_str(&service.parser().screen().contents_formatted());
        screen.redraw(now.as_bytes());
        let lines = all_lines(&screen);
        let expected = (1..=above).chain(178..=200).map(|n| format!("line {n}"));
        assert_eq!(lines, expected.collect::<Vec<_>>());
    }

    #[test]
    fn what_needs_the_server_does_not_hold_up_local_work() {
        assert!(goes_far(&Request::Teams) && goes_far(&Request::Logout));
        assert!(!goes_far(&Request::ListSessions) && !goes_far(&Request::RemoteSet { on: false }));
    }

    #[test]
    fn a_change_is_told_until_the_watch_believes_it_and_then_not_again() {
        let mut told = Told::default();
        let quiet = Look::default();
        let mut agents = quiet.clone();
        agents.agents = Some(Vec::new());
        let heard = |told: &mut Told, look: &Look| (0..5).filter(|_| told.is_news(look)).count();
        assert_eq!(heard(&mut told, &quiet), usize::from(weavr_app_model::watch::SURE));
        assert_eq!(heard(&mut told, &agents), usize::from(weavr_app_model::watch::SURE));
    }
}
