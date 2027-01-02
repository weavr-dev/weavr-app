//! The window: what is open, what the service said last, and every command.
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    Context, Entity, FocusHandle, FontWeight, ScrollHandle, SharedString, Subscription, SystemNotification, TextRun, Window,
    WindowBounds, prelude::*, px,
};
use tokio::sync::mpsc::UnboundedReceiver;
use weavr_app_model::asked::{self, Asked};
use weavr_app_model::keymap::{Command, Needs, Side, TABLE};
use weavr_app_model::launch::Choice;
use weavr_app_model::live_code::LiveCode;
use weavr_app_model::mac::MAC;
use weavr_app_model::names;
use weavr_app_model::panes;
use weavr_app_model::places;
use weavr_app_model::questions::{self, Question};
use weavr_app_model::round::{Candidate, Round, Step};
use weavr_app_model::settings::{Look as Colours, Settings};
use weavr_app_model::share::Read;
use weavr_app_model::text::Lang;
use weavr_app_model::tree::{self, Ended, Project, Row, Terminal};
use weavr_app_model::unsent::{Begun, Unsent};
use weavr_app_model::watch::{Mark, News, Sample, Watch};
use weavr_client::{OtherTool, PairPicture, RelayError, RemoteStatus, Request, Response, SessionView, StageView};
use weavr_types::{Direction, Layout, PaneId, Panes, Provider, Rect, SessionId, SessionState, SplitDir, workspace_key};

use super::closing::{Part, Spot};
use super::column::LIST_TOP;
use super::field::Field;
use super::going_on::runs_in;
use super::keyboard::{Keyboard, Offer};
use super::layouts::Stored;
use super::left_behind::LookedAt;
use super::moving::{Grip, Order, Thing};
use super::overlay::{Dialog, MenuItem, Overlay, Page};
use super::peek::Peeked;
use super::steady::Shown;
use super::style::{REM, Style, t, tf, ui_font};
use super::team_view::Desk;
use super::terminal::{TerminalEvent, TerminalView};
use super::updates_view::Updates;
use crate::link::{Colours as LinkColours, LOOK_BESIDE, LOOK_EVERY, LOOK_HIDDEN, Link, Look, Trouble, Update};
use crate::shares::Shares;

pub const TITLE_HEIGHT: f32 = 44.;
const BAND_HEIGHT: f32 = 58.;
/// With its buttons on a line of their own.
const TALL_BAND_HEIGHT: f32 = 96.;
/// Where the right part of the window is narrower than this, the words and the buttons of a band
/// do not fit beside each other, and the title bar leaves out what can be left out.
const TIGHT: f32 = 628.;
pub const MESSAGE_SHOWN: Duration = Duration::from_secs(6);
pub const FAILURE_SHOWN: Duration = Duration::from_secs(12);

pub enum Service {
    Starting,
    Up,
    /// Since when what is shown is old, if anything was seen at all.
    Down(Trouble, Option<Instant>),
}

/// The project whose tabs are shown.
pub struct Open {
    pub path: PathBuf,
    pub key: String,
    pub layout: Layout,
}

pub struct Message {
    id: u64,
    pub text: SharedString,
    /// The terminal it is about.
    pub about: Option<String>,
    pub offer: Option<Offer>,
    pub failure: bool,
}

impl Message {
    pub fn serial(&self) -> u64 {
        self.id
    }
}

/// Where a new terminal goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Tab,
    Right,
    Below,
    /// A pane that is there and empty.
    Pane(PaneId),
}

pub struct Shell {
    pub link: Link,
    pub settings: Settings,
    pub settings_file: PathBuf,
    /// Where pictures and keys go that are pasted for an agent, and which pictures each got.
    pub given: crate::given::Given,
    pub pictures: HashMap<String, Vec<PathBuf>>,
    pub service: Service,
    pub look: Look,
    pub watch: Watch,
    /// Since when things that must be read are on the screen as they are.
    pub shown: Shown,
    /// Finished and not looked at, as it was written down last.
    done: HashSet<String>,
    pub questions: Vec<Question>,
    /// Answers being written, by question. They stay when the panel is closed.
    pub written: HashMap<String, Entity<Field>>,
    /// The same and begun questions as text, for the next window: where, and what is there.
    pub unsent: Unsent,
    pub unsent_file: PathBuf,
    pub unsent_kept: Option<String>,
    pub unsent_soon: Option<gpui::Task<()>>,
    /// What this person asked teammates, the newest first.
    pub asked: Vec<Asked>,
    /// Answers nobody has looked at yet.
    pub unread: HashSet<String>,
    /// Shown here, and the service was told: its next words may still be older.
    reading: HashSet<String>,
    /// The service has listed this person's questions since it is there.
    pub heard: bool,
    /// Questions put aside, with the time of their last change.
    pub later: HashMap<String, i64>,
    pub desk: Desk,
    pub shares: Shares,
    /// The code for a new browser, its number, and the picture of both for a phone.
    pub code: Option<(String, u64, Option<Rc<PairPicture>>)>,
    /// It came just now and is still to be brought into sight.
    pub code_arrived: Rc<Cell<bool>>,
    pub open: Option<Open>,
    /// Places where a program is being started, by project; without a pane it is a project that
    /// has none yet. A second click does not start a second one there.
    starting: HashSet<(String, Option<PaneId>)>,
    /// Terminals the service was asked for and has not answered yet: they get their place then.
    pub asked_to_start: usize,
    /// Soon those that were started elsewhere get a tab.
    pub placing: Option<gpui::Task<()>>,
    /// What was started again in the place of what ended.
    pub again: HashMap<String, SessionId>,
    /// The question that was answered last, as it was then: a second click is not another answer.
    pub decided: Option<Question>,
    /// A project being opened, so that a second click does not open it twice.
    pub opening: Option<String>,
    pub views: HashMap<String, (Entity<TerminalView>, Subscription)>,
    /// The terminal that is searched, and the field.
    pub find: Option<(String, Entity<Field>)>,
    /// All running terminals.
    pub terminals: Vec<Terminal>,
    /// Names of terminals after the agents in them.
    agent_names: HashMap<String, String>,
    /// Which agent was in a terminal when it was looked at last, also of those that ended since.
    pub last_agents: HashMap<String, String>,
    pub round: Round,
    pub alone: Option<PaneId>,
    /// The room of all panes and the text size of the system when they were drawn last.
    pub drawn_in: Cell<(Rect, f32)>,
    pub overlay: Option<Overlay>,
    pub messages: Vec<Message>,
    next_message: u64,
    /// The keyboard is here when no terminal, field or tree has it.
    pub focus: FocusHandle,
    pub tree_focus: FocusHandle,
    /// The list of what changed in the projects, while it is open.
    pub changes: Option<Box<super::changes::Changes>>,
    pub changes_opened: u64,
    /// Said already that the running service is older.
    told_older: bool,
    /// All of what lies over the terminals: Tab stays in it.
    pub over: FocusHandle,
    /// The first part of whatever lies over the terminals.
    pub panel: FocusHandle,
    /// The folder field of the first run.
    pub first: Option<Dialog>,
    pub tree_at: usize,
    /// What that row is for.
    pub tree_on: Option<String>,
    /// The column lies over the terminals in a narrow window.
    pub column_over: bool,
    pub peek: super::peek::Peek,
    /// What the mouse holds.
    pub drag: Option<Grip>,
    /// Told to a screen reader after a carrying that changed nothing.
    pub put_back: SharedString,
    /// The tab or the workspace that was pressed last, if nothing else was since.
    pub clicked: Option<Thing>,
    /// Places of workspaces that were changed here a moment ago.
    pub order: Option<Order>,
    pub tree_scroll: ScrollHandle,
    pub team_scroll: ScrollHandle,
    pub mods_scroll: ScrollHandle,
    /// The tab the pointer is on.
    pub tab_under: Option<usize>,
    /// Many tabs are scrolled; the one in front is brought into sight once.
    pub tabs: ScrollHandle,
    pub tab_in_sight: Cell<Option<usize>>,
    /// The same for the row of the terminal in front.
    pub row_in_sight: Cell<Option<String>>,
    /// Terminals by id, also ended ones that are still in a pane.
    pub known: HashMap<String, SessionView>,
    /// The layouts as the service has them, by project.
    pub stored: HashMap<String, Stored>,
    /// The other projects as they were when their tabs were asked for.
    pub looked_at: LookedAt,
    /// The agents without an adapter that the service found here; `None` until it told.
    pub other_tools: Option<Vec<OtherTool>>,
    /// Knows the file of an agent with an adapter.
    pub finds: fn(Provider) -> Option<PathBuf>,
    /// Where the programs of the other agents are looked for.
    pub looks_on: fn() -> OsString,
    /// Chosen row of an empty pane's list.
    pub empty_at: usize,
    /// A key moved it or the keyboard: where it is now is brought into sight once.
    pub empty_moved: Cell<bool>,
    /// Counts the windows over the terminals: which one a click or a reply belongs to.
    pub opened: u64,
    pub updates: Updates,
    pub count: super::count::Count,
    pub here: weavr_app_model::here::Here,
    pub phone_messages: super::phone_messages::PhoneMessages,
    pub restarting: super::restarting::Restarting,
    /// Starts the app that is installed now; `false` if it did not work.
    pub start_again: Option<Rc<dyn Fn() -> bool>>,
    pub teaching: super::teaching::Teaching,
    pub sign_in: super::sign_in::SignIn,
    /// `None`: the service did not say it, or does not know it.
    pub history: Option<super::history_note::Switch>,
    /// A press on that switch is on its way.
    pub history_moves: bool,
    /// As above, for the switch that keeps the computer awake.
    pub awake: Option<super::awake_view::Awake>,
    pub awake_moves: bool,
    pub usage: super::usage_view::Usage,
    pub tokens: super::tokens_view::TokensPart,
    pub agents: super::agents_page::AgentsPage,
    pub artifacts: super::artifacts_view::Artifacts,
    pub jobs: super::jobs_view::Jobs,
    pub servers: super::servers_view::Servers,
    pub chats: super::chat_view::Chats,
    /// "Tell that I read". `None`: the service did not say it, or does not know it.
    pub tells_read: Option<bool>,
    /// A press on that switch is on its way.
    pub tells_read_moves: bool,
    pub taskbar: super::taskbar::Taskbar,
    pub star: super::star::Star,
    /// The line that offers to continue what ended with the service is shown.
    pub offering: bool,
    pub elsewhere: super::elsewhere::Elsewhere,
    pub closings: super::closing::Closings,
    pub placement: Option<super::usual::Placement>,
    pub helpers: super::finished::Helpers,
    wanted: Option<PathBuf>,
    /// A notification that was clicked before the project was open.
    going_to: Option<(String, String)>,
    /// Questions to teammates that the service has not answered yet.
    pub on_its_way: Vec<Begun>,
    /// What was asked to end or to go, by its id: its button is off meanwhile.
    pub ending: HashSet<String>,
    /// The header that was pressed last.
    pub pressed: Option<PaneId>,
    pub keyboard: Keyboard,
    pub mods: super::mods::Mods,
    pub talks: super::talk::Talks,
    pub numbers: super::numbers::Numbers,
    /// Teammates at terminals of this computer.
    pub visits: super::guests::Visits,
    /// How much of what a share means was on the screen.
    pub read: Rc<RefCell<Read>>,
    /// The notes that may lie over them, as they are laid out for the frame that is being drawn.
    pub covers: Rc<RefCell<Vec<gpui::Bounds<gpui::Pixels>>>>,
    /// The code of the terminal that this window shared live last, until its window is closed.
    pub live_code: Option<LiveCode>,
}

pub fn now_ms() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    i64::try_from(now.as_millis()).unwrap_or(i64::MAX)
}

/// What the service refuses, in words; everything else is shown with its code.
const REFUSALS: &[(&str, &str)] = &[
    ("invalid_alias", "refused.name"),
    ("invalid_description", "refused.about"),
    ("workspace_in_use", "refused.in_use"),
    ("caller_unverified", "refused.not_a_person"),
    ("refused_from_session", "refused.not_a_person"),
    ("not_logged_in", "refused.not_logged_in"),
    ("credential_missing", "refused.credential"),
    ("credential_unreadable", "refused.credential_unreadable"),
    ("keyring_locked", "refused.keyring"),
    ("login_changed", "refused.login_changed"),
    ("account_not_found", "refused.account_gone"),
    ("too_many_accounts", "refused.too_many_accounts"),
    ("switch_failed", "refused.switch_failed"),
    ("open_workspace_failed", "refused.open"),
    ("start_failed", "refused.start"),
    ("folder_missing", "refused.folder"),
    ("program_missing", "refused.program"),
    ("count_other_question", "count.other_question"),
    ("count_not_saved", "count.not_saved"),
    ("remote_notices_failed", "remote.notices_failed"),
    ("remote_notices_not_saved", "remote.notices_not_saved"),
    ("remote_messages_failed", "remote.messages_failed"),
    ("remote_messages_not_saved", "remote.messages_not_saved"),
    ("update_not_a_release", "updates.not_a_release"),
    ("update_managed", "updates.managed"),
    ("update_busy", "updates.busy"),
    ("update_unreachable", "updates.unreachable"),
    ("update_github_unreachable", "updates.github_unreachable"),
    ("update_not_at_github", "updates.not_at_github"),
    ("update_sources_differ", "updates.sources_differ"),
    ("update_list_unreadable", "updates.list_unreadable"),
    ("update_no_build", "updates.no_build"),
    ("update_checksum", "updates.checksum"),
    ("update_broken", "updates.broken"),
    ("update_not_writable", "updates.not_writable"),
    ("update_not_saved", "updates.not_saved"),
    ("history_bar_not_saved", "refused.history_not_saved"),
    ("agent_works", "chat.waits_work"),
    ("no_such_model", "chat.model_gone"),
    ("no_such_effort", "chat.effort_gone"),
    ("agent_asks", "chat.waits_ask"),
    ("agent_left_work", "chat.waits_left"),
    ("agent_unclear", "chat.unclear"),
    ("nothing_said", "chat.nothing_said"),
    ("conversation_unclear", "chat.conversation_unclear"),
    ("version_untried", "chat.version_untried"),
    ("invalid_name", "remote.name_wrong"),
    ("remote_name_not_saved", "remote.notices_failed"),
    ("open_elsewhere", "chat.open_elsewhere"),
    ("line_unknown", "chat.line_unknown"),
    ("did_not_stop", "chat.did_not_stop"),
    ("chat_did_not_start", "chat.gave_up"),
    ("chat_silent", "chat.gave_up"),
    ("chat_over", "chat.over"),
    ("question_gone", "chat.question_gone"),
    ("invalid_text", "chat.too_long"),
    ("awake_not_saved", "refused.history_not_saved"),
    ("artifacts_not_saved", "refused.history_not_saved"),
    ("artifact_not_found", "artifacts.lost"),
    ("server_name_invalid", "servers.wrong_name"),
    ("too_many_servers", "servers.too_many"),
    ("servers_not_saved", "refused.history_not_saved"),
    ("server_unknown", "servers.gone"),
    ("entry_gone", "agents.gone"),
    ("entry_invalid", "agents.invalid"),
    ("variable_invalid", "agents.variable_invalid"),
    ("variables_not_taken", "agents.variables_not_taken"),
    ("looks_like_a_key", "agents.looks_like_a_key"),
    ("entry_name_invalid", "agents.name_invalid"),
    ("entry_name_taken", "agents.name_taken"),
    ("too_many_entries", "agents.too_many"),
    ("entries_not_saved", "refused.history_not_saved"),
    ("program_unknown", "agents.program_unknown"),
    ("no_such_shell_command", "agents.no_command"),
    ("ssh_asks", "servers.asks"),
    ("ssh_away", "servers.away"),
    ("ssh_no_weavr", "servers.no_weavr"),
    ("ssh_old_weavr", "servers.too_old"),
    ("ssh_missing", "servers.no_ssh"),
    ("jobs_not_saved", "refused.history_not_saved"),
    ("job_not_found", "jobs.gone"),
    ("job_time_invalid", "jobs.wrong_time"),
    ("job_name_invalid", "jobs.wrong_name"),
    ("job_task_invalid", "jobs.wrong_task"),
    ("too_many_jobs", "jobs.too_many"),
    ("read_notes_not_saved", "refused.history_not_saved"),
    ("invalid_request", "refused.older"),
    ("unsupported_request", "refused.older"),
    // A service from before it was open refuses it in the words of the server.
    ("server:capability_unavailable", "refused.kind_unknown"),
    ("server_unsupported", "refused.server_old"),
    ("login_expired", "refused.login_expired"),
    ("login_refused", "refused.login_denied"),
    ("earlier_grant_kept", "refused.earlier_kept"),
    ("empty_message", "refused.message_empty"),
    ("message_too_long", "refused.message_long"),
    ("server_too_old", "refused.server_old"),
    ("shared_to_type", "refused.shared_to_type"),
    ("share_failed", "refused.share_failed"),
    ("typing_ended_only", "refused.typing_ended_only"),
    ("live_too_long", "refused.live_too_long"),
    // Before the shorter one: the first that fits counts.
    ("share_ended_here_only", "refused.sharing_over_only"),
    ("share_ended_here", "refused.sharing_over"),
    ("not_waiting", "refused.question_over"),
    ("no_draft", "refused.question_over"),
    ("gone", "refused.question_over"),
    ("no_grant", "refused.question_over"),
    ("expired", "refused.question_over"),
    ("revoked", "refused.question_over"),
    ("voided", "refused.question_over"),
    ("team_policy_denied", "refused.team_policy"),
    ("no_agent", "refused.no_agent"),
    ("still_running", "refused.still_running"),
    ("nothing_to_continue", "refused.nothing_to_continue"),
    ("unverified", "refused.unverified"),
    ("empty_question", "asked.empty"),
    ("not_linked", "refused.not_linked"),
    ("cannot_answer", "questions.cannot_answer"),
    ("server:unreachable", "refused.relay_unreachable"),
    ("server:unanswered", "refused.relay_unanswered"),
    ("server:unauthenticated", "refused.relay_unauthorized"),
    ("server:device_only", "refused.relay_unauthorized"),
    ("server:unsupported", "refused.server_old"),
    ("server:not_teammate", "refused.not_teammate"),
    ("server:team_policy_denied", "refused.team_policy"),
    ("server:invalid_duration", "refused.team_policy"),
    ("server:forbidden", "refused.role"),
    ("server:invite_invalid", "refused.invite"),
    ("server:team_full", "refused.team_full"),
    ("server:too_many_attempts", "refused.attempts"),
    ("server:invalid_request", "refused.input"),
];

/// Draws again, unless nobody can see it: a hidden window that has something to draw keeps trying.
pub fn notify_if_seen<T: 'static>(window: &Window, cx: &mut Context<T>) {
    if window.is_visible() {
        cx.notify();
    }
}

/// The person has the window before them. A minimised window can still be called active by the toolkit.
pub fn in_front(window: &Window) -> bool {
    window.is_visible() && window.is_window_active()
}

impl Shell {
    /// Asks the service less often while the window is not in use.
    fn keep_pace(&self, window: &Window) {
        self.link.look_every(match (window.is_visible(), window.is_window_active()) {
            (false, _) => LOOK_HIDDEN,
            (true, false) => LOOK_BESIDE,
            (true, true) => LOOK_EVERY,
        });
    }

    pub fn new(
        link: Link,
        mut updates: UnboundedReceiver<Update>,
        settings_file: PathBuf,
        settings: Settings,
        wanted: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Shell {
        cx.set_global(super::stops::Stops::default());
        let unsent_file = super::unsent::file_beside(&settings_file);
        let given = crate::given::Given::beside(&settings_file);
        let old = given.clone();
        let clock = cx.background_executor().clone();
        cx.background_executor()
            .spawn(async move {
                // An app stays open for days, and a key is to go after one.
                let (began, from) = (std::time::SystemTime::now(), clock.now());
                loop {
                    let now = began + clock.now().saturating_duration_since(from);
                    old.sweep(now.max(std::time::SystemTime::now()));
                    clock.timer(crate::given::SWEPT_EVERY).await;
                }
            })
            .detach();
        let talks = super::talk::Talks::new(&settings_file, cx);
        let unsent = Unsent::read(&std::fs::read_to_string(&unsent_file).unwrap_or_default());
        cx.spawn_in(window, async move |this, cx| {
            while let Some(update) = updates.recv().await {
                if this.update_in(cx, |this, window, cx| this.on_update(update, window, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        // "4 min" grows although nothing happens.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(20)).await;
                if this.update_in(cx, |_: &mut Shell, window, cx| notify_if_seen(window, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        Self::follow_team_shares(window, cx);
        Self::follow_updates(window, cx);
        Self::follow_the_count(window, cx);
        cx.observe_window_activation(window, Self::on_activation).detach();
        // Coming back from the taskbar is not always told as an activation.
        cx.observe_window_visibility(window, |this, _, window, cx| this.on_activation(window, cx)).detach();
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = this.update(cx, |this: &mut Shell, cx| {
                this.save_settings(cx);
                this.save_unsent(cx);
            });
            true
        });
        // Cmd+Q and the Dock close no window first.
        if MAC {
            let keep = |this: &mut Shell, cx: &mut Context<Shell>| {
                this.save_settings(cx);
                this.save_unsent(cx);
                std::future::ready(())
            };
            cx.on_app_quit(keep).detach();
        }
        cx.observe_window_appearance(window, |this, window, cx| this.restyle(window, cx)).detach();
        cx.observe_window_bounds(window, |this, window, cx| this.keep_place(window, cx)).detach();
        // What had the keyboard went away, a card with its button for example.
        cx.on_focus_lost(window, |this, window, cx| match this.overlay {
            _ if this.keep_keyboard_in_visits(window, cx) => {}
            Some(_) if this.over_the_terminals().is_some() => window.focus(&this.panel.clone(), cx),
            // The name that was being changed went away.
            Some(_) => this.close_overlay(window, cx),
            None if this.is_adrift() => window.focus(&this.focus.clone(), cx),
            None => this.focus_terminal(window, cx),
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let unseen = settings.unseen.clone();
        let star = super::star::Star::new(&settings_file);
        link.show_colours(link_colours(cx));
        Shell {
            link,
            settings,
            unsent_kept: unsent.write(),
            unsent,
            unsent_file,
            unsent_soon: None,
            given,
            pictures: HashMap::new(),
            settings_file,
            service: Service::Starting,
            look: Look::default(),
            watch: Watch::remembering(unseen),
            shown: Shown::new(cx.background_executor().clone()),
            done: HashSet::new(),
            questions: Vec::new(),
            written: HashMap::new(),
            asked: Vec::new(),
            unread: HashSet::new(),
            reading: HashSet::new(),
            heard: false,
            later: HashMap::new(),
            desk: Desk::default(),
            shares: Shares::default(),
            code: None,
            code_arrived: Rc::default(),
            open: None,
            starting: HashSet::new(),
            asked_to_start: 0,
            placing: None,
            again: HashMap::new(),
            decided: None,
            opening: None,
            views: HashMap::new(),
            find: None,
            terminals: Vec::new(),
            agent_names: HashMap::new(),
            last_agents: HashMap::new(),
            round: Round::default(),
            alone: None,
            drawn_in: Cell::new((Rect { x: 0, y: 0, width: 0, height: 0 }, 1.)),
            overlay: None,
            messages: Vec::new(),
            next_message: 0,
            focus,
            tree_focus: cx.focus_handle(),
            changes: None,
            changes_opened: 0,
            told_older: false,
            over: cx.focus_handle(),
            panel: cx.focus_handle().tab_index(0).tab_stop(true),
            first: None,
            tree_at: 0,
            tree_on: None,
            column_over: false,
            peek: Default::default(),
            drag: None,
            put_back: SharedString::default(),
            clicked: None,
            order: None,
            tree_scroll: ScrollHandle::new(),
            team_scroll: ScrollHandle::new(),
            mods_scroll: ScrollHandle::new(),
            tab_under: None,
            tabs: ScrollHandle::new(),
            tab_in_sight: Cell::new(None),
            row_in_sight: Cell::new(None),
            known: HashMap::new(),
            stored: HashMap::new(),
            looked_at: LookedAt::default(),
            other_tools: None,
            finds: weavr_client::find,
            looks_on: weavr_client::search_path,
            empty_at: 0,
            empty_moved: Cell::new(false),
            opened: 0,
            updates: Updates::default(),
            count: Default::default(),
            here: Default::default(),
            phone_messages: Default::default(),
            restarting: Default::default(),
            start_again: None,
            teaching: Default::default(),
            sign_in: Default::default(),
            history: None,
            history_moves: false,
            awake: None,
            awake_moves: false,
            usage: Default::default(),
            tokens: Default::default(),
            agents: Default::default(),
            artifacts: Default::default(),
            jobs: Default::default(),
            servers: Default::default(),
            chats: Default::default(),
            tells_read: None,
            tells_read_moves: false,
            taskbar: Default::default(),
            star,
            offering: false,
            elsewhere: Default::default(),
            closings: Default::default(),
            placement: None,
            helpers: Default::default(),
            wanted,
            going_to: None,
            on_its_way: Vec::new(),
            ending: HashSet::new(),
            pressed: None,
            keyboard: Keyboard::default(),
            mods: Default::default(),
            talks,
            numbers: Default::default(),
            visits: Default::default(),
            read: Default::default(),
            covers: Default::default(),
            live_code: None,
        }
    }

    // ---- what the service says ----

    pub fn on_update(&mut self, update: Update, window: &mut Window, cx: &mut Context<Self>) {
        match update {
            Update::Starting => self.service = Service::Starting,
            Update::Down(trouble) => {
                // The next service knows nothing of what the tools said.
                self.usage.asked_ms = 0;
                let since = match &self.service {
                    Service::Up => Some(Instant::now()),
                    Service::Down(_, since) => *since,
                    Service::Starting => None,
                };
                let again = self.is_restarting();
                self.service = if again { Service::Starting } else { Service::Down(trouble, since) };
                self.freeze(true, cx);
                self.leave_the_others(cx);
                self.talks.told = None;
                if again {
                    self.on_down_while_restarting(window, cx);
                }
            }
            Update::Look(look) => {
                let back = !matches!(self.service, Service::Up);
                self.service = Service::Up;
                let older = look.older && !std::mem::replace(&mut self.told_older, look.older);
                self.on_look(*look, window, cx);
                self.keep_pace(window);
                self.link.took();
                if older {
                    self.say(t(cx, "updates.older"), None, false, cx);
                }
                if back {
                    self.look_for_others(cx);
                    self.tell_the_count_anew();
                    self.look_at_the_count(window, cx);
                    (self.history, self.history_moves) = (None, false);
                    self.load_history(window, cx);
                    (self.awake, self.awake_moves) = (None, false);
                    self.load_awake(window, cx);
                    self.look_at_servers(window, cx);
                    self.ask_entries(Request::AgentEntries, window, cx);
                    (self.tells_read, self.tells_read_moves) = (None, false);
                    self.mods.tools_asked = false;
                    self.looked_at.forget();
                    self.others_go_on_next();
                    let opens = self.next_project().map(|path| workspace_key(&path));
                    self.look_at_the_others(opens.as_deref(), window, cx);
                    self.come_back(window, cx);
                    self.on_up_while_restarting(window, cx);
                } else {
                    self.look_at_the_others(None, window, cx);
                }
            }
        }
        self.leave_empty_visits(window, cx);
        // A hidden window draws no frames.
        self.watch_finished(window, cx);
        self.tell_taskbar(window, cx);
        notify_if_seen(window, cx);
    }

    fn freeze(&mut self, frozen: bool, cx: &mut Context<Self>) {
        for (view, _) in self.views.values() {
            view.update(cx, |v, cx| {
                v.frozen = frozen;
                cx.notify();
            });
        }
    }

    /// The service answers, for the first time or again.
    fn come_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Views of the time before are cut off; new ones are attached.
        self.leave_views(window, cx);
        self.views.clear();
        self.open_something(window, cx);
    }

    /// What was asked for, what is open, or what was used last; else it asks for a folder.
    pub fn open_something(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.next_project();
        self.wanted = None;
        match next {
            Some(path) => self.bring_project(path, false, window, cx),
            // With what is written there already.
            None if self.first.is_some() => {}
            None => self.open_first_run(window, cx),
        }
    }

    fn next_project(&self) -> Option<PathBuf> {
        let open = self.open.as_ref().map(|open| open.path.clone());
        self.wanted.clone().or(open).or_else(|| self.last_project())
    }

    /// The project of last time, or else the one used last.
    fn last_project(&self) -> Option<PathBuf> {
        let known = &self.look.workspaces;
        let kept = known.iter().find(|w| Some(workspace_key(&w.path)) == self.settings.project);
        kept.or_else(|| known.iter().max_by_key(|w| w.updated_at_ms)).map(|w| w.path.clone())
    }

    fn on_look(&mut self, look: Look, window: &mut Window, cx: &mut Context<Self>) {
        let whose = self.whose();
        self.look = look;
        if self.whose() != whose {
            self.forget_account();
            if matches!(self.overlay, Some(Overlay::Settings(Page::Team))) {
                self.load_page(Page::Team, window, cx);
            }
        }
        self.keep_order();
        let had_a_tab: Vec<String> = self.terminals.iter().filter(|t| t.tab.is_some()).map(|t| t.id.clone()).collect();
        self.learn(self.look.sessions.clone());
        let samples = self.look.agents.iter().flatten().map(sample).collect();
        let news = self.watch.observe(now_ms(), samples);
        self.refresh(window);
        for (id, news) in news {
            if !self.seen(&id, window) {
                self.tell(&id, news, window, cx);
            }
        }
        let runs: HashSet<String> = self.terminals.iter().map(|t| t.id.clone()).collect();
        self.watch.only(|id| runs.contains(id) || self.closings.has(id));
        // At once, for the computer may go off.
        let done = self.watch.done();
        if done != self.done {
            self.done = done;
            self.save_settings(cx);
        }
        self.on_visits(window, cx);
        self.on_questions(window, cx);
        self.on_answers(window, cx);
        self.on_talk(window, cx);
        self.look_at_pairing();
        self.tell_names(window, cx);
        // Later ones come with the time.
        if self.desk.theirs.is_none() || !self.logged_in() {
            self.look_at_team_shares(window, cx);
        }
        self.look_at_started(cx);
        self.type_lines(cx);
        self.tell_mods(cx);
        self.place_unseen(window, cx);
        self.place_started_soon(window, cx);
        // The service drops the pane of one that was ended on purpose, by a script or an agent too.
        if had_a_tab.iter().any(|id| self.has_ended(id)) {
            self.look_at_layout(window, cx);
        }
        self.look_for_skill(cx);
        self.note_the_day(window);
        self.tell_of_history(window, cx);
        self.look_at_usage(window, cx);
        self.look_at_artifacts(window, cx);
        self.look_at_jobs(window, cx);
        self.look_at_chats(window, cx);
        // Views of ended terminals stay only while they are on the screen.
        let shown = self.shown_terminals();
        let running: HashSet<&str> = self.terminals.iter().map(|t| t.id.as_str()).collect();
        self.views.retain(|id, _| running.contains(id.as_str()) || shown.contains(id));
        self.tell_views(cx);
        let kept: HashSet<String> = self
            .known
            .keys()
            .filter(|id| running.contains(id.as_str()) || self.has_a_tab(id) || self.closings.has(id))
            .cloned()
            .collect();
        self.known.retain(|id, _| kept.contains(id));
        self.helpers.only(|id| kept.contains(id));
    }

    /// Builds the list of terminals from the last look and the open layout.
    pub fn refresh(&mut self, window: &Window) {
        if in_front(window) {
            for id in self.shown_terminals() {
                // Not what finishes before their eyes: that was not there at the last look.
                if self.watch.looked_at(&id) && self.done.contains(&id) {
                    self.star.was_of_use(self.shown.now());
                }
            }
        }
        self.shares = Shares::new(&self.look.shares, now_ms());
        let layout = self.open.as_ref().map(|o| &o.layout);
        let place = |s: &SessionView| self.layout_of(&workspace_key(s.listed_in())).and_then(|l| panes::tab_of(l, &s.id));
        let there = |s: &&SessionView| s.state == SessionState::Running && !self.closings.has(&s.id);
        // One that has not said yet what it does is an agent too.
        let named = |id: &str| self.look.agents.iter().flatten().find(|one| one.session_id == id).map(|one| one.name.as_str());
        let no_tab = |s: &SessionView| self.stored.contains_key(&workspace_key(s.listed_in())) && place(s).is_none();
        let running = self.look.sessions.iter().filter(there);
        self.terminals = running
            .map(|s| Terminal {
                id: s.id.clone(),
                name: s.alias.clone(),
                project: workspace_key(s.listed_in()),
                folder: s.listed_in().to_owned(),
                runs_in: runs_in(s),
                starter: self.starter_of(s),
                depth: 0,
                about: s.description.clone(),
                started_ms: s.started_at_ms,
                agent: self.watch.agent(&s.id).or_else(|| named(&s.id)).map(str::to_owned),
                agent_name: None,
                mark: self.watch.mark(&s.id),
                since: self.watch.since(&s.id),
                children: self.watch.children(&s.id).to_vec(),
                shared: self.shares.reach(s),
                tab: layout.and_then(|l| panes::tab_of(l, &s.id)).map(|(tab, _)| tab),
                place: place(s).map(|(tab, _)| tab),
                pinned_from: None,
                stays: no_tab(s),
            })
            .collect();
        let mut agents = std::mem::take(&mut self.last_agents);
        agents.retain(|id, _| self.terminal(id).is_none() && self.has_a_tab(id));
        agents.extend(self.terminals.iter().filter_map(|t| Some((t.id.clone(), t.agent.clone()?))));
        self.last_agents = agents;
        // A tab whose program ended by itself keeps the name it had.
        let mut kept = self.agent_names.clone();
        kept.retain(|id, _| self.terminal(id).is_none() && self.has_a_tab(id));
        self.agent_names = names::of_agents(&self.agent_names, &self.terminals, &kept);
        for terminal in &mut self.terminals {
            terminal.agent_name = self.agent_names.get(&terminal.id).cloned();
        }
    }

    /// In the order of the column.
    pub fn projects(&self) -> Vec<Project> {
        let one = |w: &weavr_client::WorkspaceView| Project {
            key: workspace_key(&w.path),
            name: w.title.clone().unwrap_or_else(|| folder_name(&w.path)),
            folder: w.path.clone(),
            place: w.place,
        };
        let mut projects: Vec<_> = self.look.workspaces.iter().map(one).collect();
        tree::sort(&mut projects);
        projects
    }

    /// The project a terminal is in, by its folder where nobody opened the project yet.
    pub fn project_of(&self, terminal: &Terminal) -> String {
        let known = self.projects().into_iter().find(|p| p.key == terminal.project);
        known.map_or_else(|| folder_name(&terminal.folder), |p| p.name)
    }

    pub fn project_name(&self) -> String {
        let key = self.open.as_ref().map(|o| o.key.as_str()).unwrap_or_default();
        self.projects().into_iter().find(|p| p.key == key).map(|p| p.name).unwrap_or_default()
    }

    /// Terminals in the panes that are on the screen now.
    pub fn shown_terminals(&self) -> Vec<String> {
        let Some(tab) = self.open.as_ref().and_then(|o| o.layout.active()) else { return Vec::new() };
        let shown = panes::panes(tab).into_iter().filter(|(p, _)| self.alone.is_none_or(|a| a == *p));
        shown.filter_map(|(_, id)| id.map(str::to_owned)).collect()
    }

    fn seen(&self, id: &str, window: &Window) -> bool {
        in_front(window) && self.shown_terminals().iter().any(|s| s == id)
    }

    /// The terminal that has the keyboard, or had it before a panel was opened.
    pub fn current(&self) -> Option<String> {
        let tab = self.open.as_ref()?.layout.active()?;
        panes::focused(tab).map(str::to_owned)
    }

    pub fn terminal(&self, id: &str) -> Option<&Terminal> {
        self.terminals.iter().find(|t| t.id == id)
    }

    /// The name of a terminal, also of one that has just ended.
    pub fn terminal_name(&self, id: &str) -> Option<String> {
        self.known.get(id).map(|s| s.alias.clone())
    }

    /// What it is called on the screen where there is little room.
    pub fn shown_name(&self, id: &str) -> Option<String> {
        let kept = || self.agent_names.get(id).cloned().or_else(|| self.terminal_name(id));
        self.terminal(id).map(|t| t.short_name().to_owned()).or_else(kept)
    }

    /// And where there is more.
    pub fn full_name(&self, id: &str) -> Option<String> {
        self.terminal(id).map(Terminal::full_name).or_else(|| self.shown_name(id))
    }

    /// The words for a command, about this terminal. What has ended keeps nothing running.
    pub fn command_words(&self, command: Command, about: Option<&str>, cx: &gpui::App) -> SharedString {
        if command == Command::ClosePane && about.is_some_and(|id| self.has_ended(id)) {
            return t(cx, "pane.close");
        }
        if command == Command::Pin && about.is_some_and(|id| self.is_pinned(id)) {
            return t(cx, "cmd.unpin");
        }
        if command == Command::PinTab && self.open.as_ref().and_then(|open| open.layout.active()).is_some_and(|tab| tab.pinned) {
            return t(cx, "cmd.unpin_tab");
        }
        if command == Command::PinLine
            && let Some((view, _)) = about.and_then(|id| self.views.get(id))
            && view.read(cx).line_to_pin(None).is_some_and(|row| view.read(cx).is_pinned(row))
        {
            return t(cx, "cmd.unpin_line");
        }
        t(cx, TABLE.iter().find(|e| e.command == command).map(|e| e.text).unwrap_or_default())
    }

    // ---- telling the person ----

    fn tell(&mut self, id: &str, news: News, window: &mut Window, cx: &mut Context<Self>) {
        let Some(terminal) = self.terminal(id).cloned() else { return };
        let project = self.project_of(&terminal);
        let values = [("name", terminal.short_name()), ("project", project.as_str())];
        let (key, wanted) = match news {
            News::NeedsYou => ("told.waiting", self.settings.tell_waiting),
            News::Finished => ("told.finished", self.settings.tell_finished),
        };
        if in_front(window) {
            if self.settings.messages {
                self.say(tf(cx, key, &values), Some(id.to_owned()), false, cx);
            }
        } else if wanted {
            // Names only: never what is on the screen (WR-UI-09).
            self.notify_windows(id, tf(cx, key, &values), window, cx);
        }
    }

    pub fn notify_windows(&self, tag: &str, title: SharedString, window: &Window, cx: &mut Context<Self>) {
        window.request_attention();
        cx.show_system_notification(SystemNotification {
            tag: tag.to_owned().into(),
            title,
            body: t(cx, "told.click"),
            actions: Vec::new(),
        });
    }

    /// A Windows notification was clicked.
    pub fn on_notification(&mut self, tag: &str, window: &mut Window, cx: &mut Context<Self>) {
        window.activate_window();
        self.close_visits(window, cx);
        self.close_choice(window, cx);
        // What a mod told is about nothing that could be opened.
        if tag.starts_with("mod:") {
            return;
        }
        if !self.open_if_question(tag, window, cx) && !self.open_if_message(tag, window, cx) {
            self.go_to(tag, window, cx);
        }
    }

    /// Messages and notifications are about a terminal, a question or what a teammate shares.
    pub fn open_if_question(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.their_shares().iter().any(|s| s.id == id) {
            self.choose_team_share(id, window, cx);
            return true;
        }
        let is = self.questions.iter().any(|q| q.id == id) || self.asked.iter().any(|a| a.id == id);
        if is {
            self.open_questions(Some(id.to_owned()), window, cx);
        }
        is
    }

    /// Tells once how a question to a teammate's agent went, if somebody waited for it here.
    /// Tells which of this person's questions ended. The service knows whether any surface has
    /// shown it; an older one does not say, then what this window saw waiting counts.
    fn on_answers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.look.asked.as_ref().map(asked::read).unwrap_or_default();
        let before = std::mem::take(&mut self.asked);
        let first = !std::mem::replace(&mut self.heard, self.look.asked.is_some());
        self.reading.retain(|id| list.iter().any(|a| a.id == *id));
        self.unread.retain(|id| list.iter().any(|a| a.id == *id && a.unread.is_none()));
        let mut news = Vec::new();
        for a in list.iter().filter(|a| !a.waits() && !self.reading.contains(&a.id)) {
            let old = before.iter().find(|b| b.id == a.id);
            let new = match a.unread {
                Some(unread) => unread && old.is_none_or(|b| b.unread != Some(true)),
                None => old.is_some_and(Asked::waits) && a.state != asked::State::Ended("asked.cancelled"),
            };
            if new || a.unread == Some(true) {
                self.unread.insert(a.id.clone());
            }
            // What came before the window did is only marked.
            if new && !first {
                news.push(a.clone());
            }
        }
        self.asked = list;
        self.read_answer(window, cx);
        news.retain(|a| self.unread.contains(&a.id));
        for a in news {
            let answered = matches!(a.state, asked::State::Answered { .. });
            // Who, never what (WR-UI-09).
            let key = match a.state {
                _ if answered => "told.answer",
                asked::State::Ended("asked.declined") => "told.said_no",
                _ => "told.no_answer",
            };
            let text = tf(cx, key, &[("who", &a.owner), ("target", &format!("@{}/{}", a.owner, self.name_of_asked(&a)))]);
            if !in_front(window) && self.settings.tell_questions {
                self.notify_windows(&a.id, text, window, cx);
            } else if in_front(window) && self.settings.messages {
                self.say(text, Some(a.id), false, cx);
            }
        }
    }

    /// The panel shows how a question ended and the person is here: it is read, in every surface.
    pub fn read_answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Questions(panel)) = &self.overlay else { return };
        let Some(id) = panel.chosen.clone() else { return };
        if !in_front(window) || !self.unread.remove(&id) {
            return;
        }
        let kept_by_service = self.asked.iter().any(|a| a.id == id && a.unread == Some(true));
        if kept_by_service && self.reading.insert(id.clone()) {
            // If the service did not hear it, the answer stays new.
            self.try_ask(Request::Conversation { request_id: id.clone() }, window, cx, move |this, reply, _, _| {
                if reply.is_err() {
                    this.reading.remove(&id);
                }
            });
        }
    }

    fn on_questions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answered = self.look.questions.is_some();
        let list = self.look.questions.as_deref().map(questions::read).unwrap_or_default();
        let known: HashSet<String> = self.questions.iter().filter(|q| q.needs_owner()).map(|q| q.id.clone()).collect();
        for q in list.iter().filter(|q| q.needs_owner() && !known.contains(&q.id)) {
            if !in_front(window) && self.settings.tell_questions {
                self.notify_windows(&q.id, tf(cx, "told.question", &[("who", &q.from)]), window, cx);
            }
        }
        self.tell_what_became(&list, window, cx);
        self.later.retain(|id, _| list.iter().any(|q| q.id == *id));
        // What somebody is writing outlives a moment in which the service does not say.
        self.written.retain(|id, _| !answered || list.iter().any(|q| q.id == *id && q.is_open()));
        let shown = match &self.overlay {
            Some(Overlay::Questions(panel)) => panel.chosen.clone(),
            _ => None,
        };
        let as_it_was = |list: &[Question]| list.iter().find(|q| Some(&q.id) == shown.as_ref()).cloned();
        let changed = as_it_was(&self.questions) != as_it_was(&list);
        self.questions = list;
        if answered {
            self.restore_answers(cx);
        }
        // The keyboard does not stay on a button that is another one now.
        let writing = self.written.values().any(|field| field.read(cx).focus.is_focused(window));
        if changed && !writing {
            window.focus(&self.panel.clone(), cx);
        }
    }

    /// The card goes with a yes: that the agent is at it, and that its answer went out, is told.
    fn tell_what_became(&mut self, list: &[Question], window: &Window, cx: &mut Context<Self>) {
        use questions::State::{Answering, Asked, Sent};
        if !in_front(window) || !self.settings.messages {
            return;
        }
        let shown = match &self.overlay {
            Some(Overlay::Questions(panel)) => panel.chosen.clone(),
            _ => None,
        };
        let mut news = Vec::new();
        for q in list.iter().filter(|q| Some(&q.id) != shown.as_ref()) {
            let Some(before) = self.questions.iter().find(|b| b.id == q.id) else { continue };
            let key = match (&before.state, &q.state) {
                (Asked, Answering(_)) if q.queued => "told.waits_for_agent",
                (Asked, Answering(_)) => "told.answering",
                (Answering(_), Answering(_)) if before.queued && !q.queued => "told.answering",
                (Asked | Answering(_), Sent(_)) if !q.by_owner => "told.answer_went",
                _ => continue,
            };
            news.push((q.id.clone(), tf(cx, key, &[("who", &q.from)])));
        }
        for (id, text) in news {
            self.say(text, Some(id), false, cx);
        }
    }

    /// The question the card shows: the oldest that needs its owner and was not put aside.
    pub fn waiting_question(&self) -> Option<&Question> {
        let aside = |q: &Question| self.later.get(&q.id) == Some(&q.updated_ms);
        self.questions.iter().find(|q| q.needs_owner() && !aside(q))
    }

    /// Its number, by which it can be taken away again.
    pub fn say_noted(&mut self, text: SharedString, about: String, cx: &mut Context<Self>) -> u64 {
        self.say(text, Some(about), false, cx);
        self.next_message
    }

    pub fn say(&mut self, text: SharedString, about: Option<String>, failure: bool, cx: &mut Context<Self>) {
        // One line for each terminal, three in all.
        self.messages.retain(|m| about.is_none() || m.about != about);
        let time = if failure { FAILURE_SHOWN } else { MESSAGE_SHOWN };
        self.show_message(Message { id: 0, text, about, offer: None, failure }, time, cx);
    }

    /// Something to read for so long, about nothing that a click could go to.
    pub fn say_for(&mut self, text: SharedString, time: Duration, cx: &mut Context<Self>) {
        self.show_message(Message { id: 0, text, about: None, offer: None, failure: false }, time, cx);
    }

    /// A message that does something when it is clicked.
    pub fn say_and_offer(&mut self, text: SharedString, offer: Offer, time: Duration, cx: &mut Context<Self>) {
        self.forget_offer(&offer);
        self.show_message(Message { id: 0, text, about: None, offer: Some(offer), failure: false }, time, cx);
    }

    pub fn forget_offer(&mut self, offer: &Offer) {
        self.messages.retain(|m| m.offer.as_ref() != Some(offer));
    }

    fn show_message(&mut self, message: Message, time: Duration, cx: &mut Context<Self>) {
        self.next_message += 1;
        let id = self.next_message;
        self.messages.insert(0, Message { id, ..message });
        self.messages.truncate(3);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            let _ = this.update(cx, |this, cx| this.dismiss(id, cx));
        })
        .detach();
        cx.notify();
    }

    pub fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) {
        self.messages.retain(|m| m.id != id);
        cx.notify();
    }

    pub fn say_refusal(&mut self, code: &str, cx: &mut Context<Self>) {
        let text = refusal(code, cx);
        self.say(text, None, true, cx);
    }

    // ---- asking the service ----

    /// Sends a request and hands the reply on. A refusal is shown and not handed on.
    pub fn ask(
        &mut self,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, Response, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        self.try_ask(request, window, cx, |this, reply, window, cx| match reply {
            Ok(reply) => then(this, reply, window, cx),
            Err(code) => this.say_refusal(&code, cx),
        });
    }

    /// Ends or removes one of several, once: until it is refused its button stays off.
    pub fn end_one(
        &mut self,
        id: &str,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        self.end_or_not(id, request, window, cx, |this, ended, window, cx| {
            if ended {
                then(this, window, cx);
            }
        });
    }

    /// The same for whoever wants to know of a refusal, too, after it was said.
    pub fn end_or_not(
        &mut self,
        id: &str,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, bool, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        if !self.ending.insert(id.to_owned()) {
            return;
        }
        let id = id.to_owned();
        self.try_ask(request, window, cx, move |this, reply, window, cx| {
            if let Err(code) = &reply {
                this.ending.remove(&id);
                this.say_refusal(code, cx);
            }
            then(this, reply.is_ok(), window, cx);
        });
        cx.notify();
    }

    /// Sends a request; `Err` holds the code of the refusal.
    pub fn try_ask(
        &mut self,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, Result<Response, String>, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let reply = self.link.ask(request);
        cx.spawn_in(window, async move |this, cx| {
            let reply = match reply.await {
                Ok(Ok(Response::Error { code })) => Err(code),
                Ok(Ok(Response::RelayRefused { error })) => Err(match error {
                    RelayError::Unauthorized => "server:unauthenticated".to_owned(),
                    RelayError::Unreachable(_) => "server:unreachable".to_owned(),
                    RelayError::Failed(_, code) => format!("server:{code}"),
                }),
                Ok(Ok(Response::LoginRefused { .. })) => Err("login_refused".to_owned()),
                Ok(Ok(Response::NotFound)) => Err("not_found".to_owned()),
                Ok(Ok(reply)) => Ok(reply),
                Ok(Err(_)) | Err(_) => Err("no_answer".to_owned()),
            };
            let _ = this.update_in(cx, |this, window, cx| {
                then(this, reply, window, cx);
                this.link.look_now();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn try_again(&mut self, cx: &mut Context<Self>) {
        self.link.look_now();
        cx.notify();
    }

    // ---- projects ----

    pub fn open_project(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.bring_project(path, true, window, cx);
    }

    /// `chosen`: by the person, who goes there with the keyboard.
    fn bring_project(&mut self, path: PathBuf, chosen: bool, window: &mut Window, cx: &mut Context<Self>) {
        let key = workspace_key(&path);
        if self.opening.as_ref() == Some(&key) {
            return;
        }
        // A terminal of another project was to be shown: that is over.
        self.going_to.take_if(|(project, _)| *project != key);
        self.opening = Some(key.clone());
        let typed = self.typed();
        self.load_layout(path, self.those_not_to_go_on(), window, cx, move |this, found, window, cx| {
            // Another project was chosen after this one.
            if this.opening.as_ref() != Some(&key) {
                return;
            }
            this.opening = None;
            let going_to = this.going_to.take().map(|(_, id)| id);
            // Somebody who typed on meanwhile is in the middle of a line.
            let goes = (chosen || going_to.is_some()) && this.typed() == typed;
            let elsewhere = this.open.as_ref().is_some_and(|open| open.key != key);
            match found {
                Ok((path, _)) if chosen && !goes && elsewhere => match going_to {
                    Some(id) => {
                        let name = this.shown_name(&id).unwrap_or_default();
                        this.say(tf(cx, "told.can_open", &[("name", &name)]), Some(id), false, cx);
                    }
                    None => this.offer_project(path, cx),
                },
                Ok((path, layout)) => this.on_opened(path, layout, going_to, goes, window, cx),
                Err(code) => {
                    let held = this.held(window, cx);
                    this.say_refusal(&code, cx);
                    this.arrange(window, cx);
                    this.keep_keyboard(&held, true, window, cx);
                }
            }
            this.go_on_elsewhere(window, cx);
        });
    }

    fn on_opened(
        &mut self,
        path: PathBuf,
        layout: Layout,
        going_to: Option<String>,
        goes: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = workspace_key(&path);
        let mut held = self.held(window, cx);
        // The terminal with the keyboard went on as another one, or the one that was chosen.
        held.terminal = held.terminal.map(|id| self.now(&id).to_owned());
        let going_to = going_to.map(|id| self.now(&id).to_owned());
        self.settings.project = Some(key.clone());
        self.save_settings(cx);
        self.alone = None;
        if self.open.as_ref().is_some_and(|open| open.key != key) {
            self.end_what_was_closed(window, cx);
        }
        self.open = Some(Open { path, key, layout });
        self.spare_the_pinned();
        self.mind_move();
        let there = goes || self.keep_pane(&held);
        if let Some(id) = going_to.filter(|_| goes) {
            // What ended may have lost its tab in the terminal interface; it gets no new one.
            if self.terminal(&id).is_some() || self.has_a_tab(&id) {
                self.show_here(&id);
            } else {
                self.say(t(cx, "told.gone"), None, true, cx);
            }
        }
        self.offer_to_go_on();
        self.place_unseen(window, cx);
        self.place_started(window, cx);
        self.arrange(window, cx);
        if goes {
            self.focus_terminal(window, cx);
        } else {
            self.keep_keyboard(&held, there, window, cx);
        }
        self.leave_open_project(window, cx);
    }

    /// Attaches what is on the screen and is not attached yet.
    pub fn arrange(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.service, Service::Up) {
            return;
        }
        for id in self.shown_terminals() {
            if self.is_chat(&id) {
                self.views.remove(&id);
                self.open_chat(&id, window, cx);
                continue;
            }
            // Letting go comes back here.
            if self.views.contains_key(&id) || self.carries_panes() {
                continue;
            }
            let attachment = self.link.attach(&id);
            let name = self.terminal_name(&id).unwrap_or_default().into();
            let view = cx.new(|cx| TerminalView::new(name, attachment, window, cx));
            let about = id.clone();
            let heard =
                cx.subscribe_in(&view, window, move |this, _, event, window, cx| this.on_terminal(&about, event, window, cx));
            self.views.insert(id, (view, heard));
        }
        // A search ends with the view it was in.
        let searched = |id: &String| self.views.get(id).is_some_and(|(view, _)| view.read(cx).find.is_some());
        if self.find.as_ref().is_some_and(|(id, _)| !searched(id)) {
            self.find = None;
        }
        self.refresh(window);
        self.tell_taskbar(window, cx);
        self.tell_views(cx);
        cx.notify();
    }

    /// In which terminals an agent is, for what their keys mean, and
    /// whether pastes are shown open.
    fn tell_views(&self, cx: &mut Context<Self>) {
        for (id, (view, _)) in &self.views {
            let agent = self.watch.agent(id);
            view.update(cx, |view, _| {
                view.set_agent(agent);
                view.open_pastes = self.settings.open_pastes;
            });
        }
    }

    fn on_terminal(&mut self, id: &str, event: &TerminalEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            TerminalEvent::Focused => {
                self.found_keyboard();
                self.show_terminals_again(cx);
                let Some(open) = &mut self.open else { return };
                let Some((tab, pane)) = panes::tab_of(&open.layout, id) else { return };
                if tab == open.layout.active_tab && open.layout.tabs[tab].focus != pane {
                    open.layout.tabs[tab].focus = pane;
                    self.save_layout(window, cx);
                }
                cx.notify();
            }
            TerminalEvent::TextSize(by) => self.grow_text(*by, cx),
            TerminalEvent::Menu(at) => {
                // The menu takes the keyboard before the terminal can say that it had it.
                self.on_terminal(id, &TerminalEvent::Focused, window, cx);
                self.open_terminal_menu(id, true, *at, window, cx);
            }
            TerminalEvent::MarkMenu(row, at) => {
                self.open_menu(vec![MenuItem::PinLine(id.to_owned(), *row)], *at, window, cx);
            }
            TerminalEvent::Open(address) => self.open_link(address, cx),
            TerminalEvent::OpenCut => self.say(t(cx, "link.cut"), None, false, cx),
            TerminalEvent::Typed => {
                self.note_typed();
                self.watch.looked_at(id);
                self.helpers.by_hand(id);
            }
            TerminalEvent::Paste(paste) => self.on_paste(id, paste, window, cx),
            TerminalEvent::Again => {
                self.start_again(id, window, cx);
            }
            TerminalEvent::Ended => {
                let continues = self.views.get(id).and_then(|(view, _)| view.read(cx).continues());
                if let Some(known) = self.known.get_mut(id) {
                    known.continues = continues.or(known.continues);
                }
                cx.notify();
            }
        }
    }

    fn on_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.note_front(window);
        notify_if_seen(window, cx);
        self.keep_pace(window);
        if !window.is_window_active() && self.holds_sizes() {
            self.drop_it(window, cx);
        }
        if !in_front(window) {
            self.tell_taskbar(window, cx);
            return self.forget_enter();
        }
        self.touch();
        for id in self.shown_terminals() {
            cx.dismiss_system_notification(&id).detach();
        }
        self.read_answer(window, cx);
        self.tell_team_shares(window, cx);
        self.refresh(window);
        self.tell_taskbar(window, cx);
        if matches!(self.overlay, Some(Overlay::Settings(Page::Terminals))) {
            // Perhaps from the settings of the system.
            self.look_at_sign_in(cx);
        }
        if matches!(self.service, Service::Up) {
            self.load_history(window, cx);
            self.load_awake(window, cx);
            self.look_at_layout(window, cx);
            self.look_at_the_count(window, cx);
        }
    }

    // ---- going somewhere ----

    /// Gives the keyboard to the pane with the focus, but takes it from nothing that lies over it
    /// or is carried with it.
    pub fn focus_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() || self.away().is_some() {
            return;
        }
        self.found_keyboard();
        if let Some(field) = self.current().and_then(|id| self.chat_field(&id)) {
            return window.focus(&field.read(cx).focus.clone(), cx);
        }
        let view = self.current().and_then(|id| self.views.get(&id));
        let handle = view.map_or(self.focus.clone(), |(view, _)| view.read(cx).focus.clone());
        window.focus(&handle, cx);
        cx.notify();
    }

    pub fn focus_pane(&mut self, pane: PaneId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.open {
            let active = open.layout.active_tab;
            if let Some(tab) = open.layout.tabs.get_mut(active) {
                tab.focus = pane;
            }
        }
        self.focus_terminal(window, cx);
    }

    /// Brings a terminal of the open project to the front, in a new tab if it has none.
    pub fn show_here(&mut self, id: &str) -> bool {
        let Some(open) = &mut self.open else { return false };
        match panes::tab_of(&open.layout, id) {
            Some((tab, pane)) => {
                open.layout.active_tab = tab;
                open.layout.tabs[tab].focus = pane;
                if self.alone.is_some_and(|a| a != pane) {
                    self.alone = None;
                }
            }
            None => {
                let Ok(session) = SessionId::parse(id) else { return false };
                let name = (open.layout.tabs.len() + 1).to_string();
                let pane = open.layout.new_tab(&name);
                open.layout.assign(pane, session);
                self.alone = None;
            }
        }
        true
    }

    /// Goes to a terminal, whatever project it is in.
    pub fn go_to(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // What names it may be older than the terminal that goes on for it.
        let id = &self.now(id).to_owned();
        let terminal = self.terminal(id).cloned();
        // It may have ended and still have its last screen in a tab.
        let here = self
            .open
            .as_ref()
            .is_some_and(|o| terminal.as_ref().is_some_and(|t| o.key == t.project) || panes::tab_of(&o.layout, id).is_some());
        let folder = terminal.map(|t| t.folder).or_else(|| self.folder_of_ended(id));
        if folder.is_none() && !here {
            return self.say(t(cx, "told.gone"), None, true, cx);
        }
        self.leave_list(cx);
        if here {
            self.show_here(id);
            self.save_layout(window, cx);
            self.arrange(window, cx);
            self.focus_terminal(window, cx);
        } else if let Some(folder) = folder {
            self.going_to = Some((workspace_key(&folder), id.to_owned()));
            self.open_project(folder, window, cx);
        }
    }

    /// Goes to a terminal because the person chose it; that ends a round.
    pub fn choose(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.round.end();
        self.overlay = None;
        self.go_to(id, window, cx);
    }

    fn next_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.go_to_begun(window, cx) {
            return;
        }
        let candidate = |t: &Terminal| {
            let waiting = t.mark == Some(Mark::Waiting);
            (waiting || t.mark == Some(Mark::Done)).then(|| Candidate { id: t.id.clone(), waiting, since: t.since })
        };
        let list: Vec<Candidate> = self.terminals.iter().filter_map(candidate).collect();
        match self.round.next(self.current().as_deref(), &list) {
            Step::Go(id) | Step::Back(id) => self.go_to(&id, window, cx),
            Step::Nothing => self.say(t(cx, "told.nothing_waits"), None, false, cx),
        }
    }

    /// To the next terminal after this one whose agent is in such a state.
    pub fn go_to_next(&mut self, is: fn(Mark) -> bool, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<&String> = self.terminals.iter().filter(|t| t.mark.is_some_and(is)).map(|t| &t.id).collect();
        let current = self.current();
        let next = ids.iter().position(|id| Some(*id) == current.as_ref()).map_or(0, |at| at + 1);
        if let Some(id) = ids.get(next).or(ids.first()).map(|id| id.to_string()) {
            self.go_to(&id, window, cx);
        }
    }

    pub fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(home) = self.round.home().map(str::to_owned) {
            self.choose(&home, window, cx);
        }
    }

    pub fn go_to_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_mut().filter(|o| index < o.layout.tabs.len()) else { return };
        open.layout.active_tab = index;
        self.alone = None;
        self.round.end();
        self.save_layout(window, cx);
        self.arrange(window, cx);
        self.focus_terminal(window, cx);
    }

    // ---- starting and ending ----

    pub fn start(&mut self, choice: Choice, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.open else { return };
        let taken = |name: &str| self.terminals.iter().any(|t| t.name.eq_ignore_ascii_case(name));
        let alias = |id: &str| self.terminal(id).map(|t| t.name.clone());
        // In a named tab it is named after the tab, as in the terminal interface.
        let by_tab = open.layout.active().filter(|_| place != Place::Tab).and_then(|tab| panes::name_in_tab(tab, alias));
        let by_program = || choice.name.as_deref().and_then(weavr_types::Alias::from_text).map(|a| a.free(taken).to_string());
        let name = by_tab.or_else(by_program);
        if choice.by_entry {
            let request = Request::StartEntry { entry: choice.id, alias: name, cwd: open.path.clone(), cols: 100, rows: 30 };
            return self.start_with(request, place, true, window, cx);
        }
        if choice.by_service {
            let (tool, cwd) = (choice.id, open.path.clone());
            let request = Request::StartAgent { tool, model: None, task: None, alias: name, cwd, cols: 100, rows: 30 };
            return self.start_with(request, place, true, window, cx);
        }
        self.start_named(name, choice.program, choice.args, place, window, cx);
    }

    pub fn start_named(
        &mut self,
        alias: Option<String>,
        program: Option<String>,
        args: Vec<String>,
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = &self.open else { return };
        let request = Request::StartSession { alias, program, args, cwd: open.path.clone(), cols: 100, rows: 30 };
        self.start_with(request, place, true, window, cx);
    }

    /// Asks the service for a new terminal and shows it at `place`, in `front` or where it is.
    pub fn start_with(&mut self, request: Request, place: Place, front: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.open else { return };
        let key = open.key.clone();
        let split_from = open.layout.active().map(|tab| tab.focus);
        // What ended in the pane that it takes over.
        let before = match place {
            Place::Pane(pane) => panes::terminal_at(&open.layout, pane),
            _ => None,
        };
        let once = match place {
            Place::Pane(pane) => Some((key.clone(), Some(pane))),
            _ if split_from.is_none() => Some((key.clone(), None)),
            _ => None,
        };
        if once.as_ref().is_some_and(|once| !self.starting.insert(once.clone())) {
            return;
        }
        let as_chat = self.opens_as_chat(&request);
        let typed = self.typed();
        self.asked_to_start += 1;
        self.try_ask(request, window, cx, move |this, reply, window, cx| {
            this.asked_to_start -= 1;
            if let Some(before) = &before {
                this.chats.moving.remove(before);
                cx.notify();
            }
            let mut held = this.held(window, cx);
            // Somebody who typed on meanwhile is in the middle of a line.
            let goes = front && this.typed() == typed;
            if let Some(once) = &once {
                this.starting.remove(once);
            }
            let session = match reply {
                Ok(Response::Session { session }) => session,
                Ok(Response::ChatMoved { session, trouble }) => {
                    if let Some(code) = trouble {
                        this.say_refusal(&code, cx);
                    }
                    session
                }
                Ok(_) => return,
                Err(code)
                    if code == "still_running"
                        && let Some(old) = &before =>
                {
                    this.views.remove(old);
                    this.arrange(window, cx);
                    this.keep_keyboard(&held, true, window, cx);
                    return this.say_refusal(&code, cx);
                }
                // It may go on already: another surface was faster, or the service by itself.
                Err(code)
                    if code == "not_found"
                        && let (Place::Pane(pane), Some(old)) = (place, before.clone()) =>
                {
                    return this.look_at_layout_and(window, cx, move |this, window, cx| {
                        let Some(open) = this.open.as_ref().filter(|open| open.key == key) else { return };
                        match panes::terminal_at(&open.layout, pane) {
                            Some(new) if new != old => {
                                if goes {
                                    this.focus_terminal(window, cx);
                                }
                            }
                            _ => this.say_refusal(&code, cx),
                        }
                    });
                }
                Err(code)
                    if code == "text_typed"
                        && let Some(id) = before.clone() =>
                {
                    return this.open_overlay(Overlay::ToChat { id, drops: true }, window, cx);
                }
                Err(code) => return this.say_refusal(&code, cx),
            };
            let Ok(id) = SessionId::parse(&session.id) else { return };
            if as_chat {
                this.agents.to_chat.insert(session.id.clone(), false);
            }
            if let Some(before) = &before {
                this.goes_on_of_a_mod(before, id.as_str());
            }
            // The person may have gone to another project meanwhile; the terminal runs there.
            let Some(open) = this.open.as_mut().filter(|o| o.key == key) else { return };
            let layout = &mut open.layout;
            let fresh = layout.tabs.len() + 1;
            let there = |pane: PaneId| layout.tabs.iter().flat_map(panes::panes).any(|(p, _)| p == pane);
            let pane = match (place, split_from) {
                // Closed meanwhile: what runs gets a tab.
                (Place::Pane(pane), _) => Some(pane).filter(|pane| there(*pane)),
                (Place::Right, Some(from)) => layout.split(from, SplitDir::SideBySide),
                (Place::Below, Some(from)) => layout.split(from, SplitDir::Stacked),
                _ => None,
            };
            let pane = pane.unwrap_or_else(|| layout.new_tab(&fresh.to_string()));
            layout.assign(pane, id.clone());
            let mut replaced = None;
            if let Some(before) = before {
                if held.terminal.as_ref() == Some(&before) {
                    held.terminal = Some(session.id.clone());
                }
                this.again.insert(before.clone(), id);
                replaced = Some(before);
            }
            if goes && let Some((tab, pane)) = panes::tab_of(layout, &session.id) {
                layout.active_tab = tab;
                layout.tabs[tab].focus = pane;
                this.alone = None;
            }
            let there = goes || this.keep_pane(&held);
            if front && !goes {
                let words = tf(cx, "told.runs", &[("name", &session.alias)]);
                this.say(words, Some(session.id.clone()), false, cx);
            }
            if let Some(before) = replaced {
                this.pin_instead(&before, &session.id, cx);
            }
            this.learn(vec![(*session).clone()]);
            this.helpers.by_hand(&session.id);
            this.look.sessions.push(*session);
            this.save_layout(window, cx);
            this.arrange(window, cx);
            if goes {
                this.focus_terminal(window, cx);
            } else {
                this.keep_keyboard(&held, there, window, cx);
            }
        });
    }

    /// Starts entry `index` of the list in an empty place.
    pub fn start_empty(&mut self, index: usize, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(choice) = self.startable().get(index).cloned() {
            self.start_chosen(choice, place, window, cx);
        }
    }

    /// Remembers what was started, to offer it first next time.
    pub fn start_chosen(&mut self, choice: Choice, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.last_start = Some(choice.id.clone());
        self.save_settings(cx);
        self.start(choice, place, window, cx);
    }

    // ---- settings ----

    pub fn save_settings(&mut self, cx: &mut Context<Self>) {
        self.settings.unseen = self.watch.unseen();
        if super::unsent::write_whole(&self.settings_file, &self.settings.write()).is_err() {
            self.say(t(cx, "told.not_saved"), None, true, cx);
        }
        self.mind_placement();
    }

    /// Changes a setting; it is seen at once and kept.
    pub fn set(&mut self, window: &mut Window, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);
        self.save_settings(cx);
        self.tell_views(cx);
        self.restyle(window, cx);
        self.tell_taskbar(window, cx);
    }

    /// Remembers where the window is; written when something else changes and when it closes.
    fn keep_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bounds = window.window_bounds();
        let maximised = matches!(bounds, WindowBounds::Maximized(_) | WindowBounds::Fullscreen(_));
        let b = bounds.get_bounds();
        let whole = |v: gpui::Pixels| f32::from(v).round() as i32;
        self.settings.window = Some((whole(b.left()), whole(b.top()), whole(b.size.width), whole(b.size.height), maximised));
        self.settings.screen = window.display(cx).and_then(|display| display.uuid().ok()).map(|id| id.to_string());
        cx.notify();
    }

    pub fn grow_text(&mut self, by: i8, cx: &mut Context<Self>) {
        self.settings.grow_text(by);
        cx.global_mut::<Style>().text_size = self.settings.text_size;
        self.save_settings(cx);
        cx.refresh_windows();
    }

    pub fn restyle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scale = cx.global::<Style>().scale;
        let mut style = Style { scale, ..style_for(&self.settings, window.appearance()) };
        if let Some(design) = self.mods.design() {
            style.theme = if style.theme.dark { design.dark } else { design.light };
            style.font = design.font.clone().map_or(style.font, Into::into);
            style.radius = design.panes.radius;
        }
        cx.set_global(style);
        self.tell_colours(cx);
        cx.refresh_windows();
    }

    /// Programs in the terminals that go by the colours hear of them.
    fn tell_colours(&self, cx: &gpui::App) {
        let colours = link_colours(cx);
        if self.link.show_colours(colours) {
            self.views.values().for_each(|(view, _)| view.read(cx).tell_colours(colours));
        }
    }

    /// Windows' text size, seen from time to time: 1 is as drawn.
    pub fn follow_text_scale(&mut self, scale: f32, window: &mut Window, cx: &mut Context<Self>) {
        if cx.global::<Style>().scale == scale && Self::scale(window) == scale {
            return;
        }
        cx.global_mut::<Style>().scale = scale;
        window.set_rem_size(px(REM * scale));
        cx.refresh_windows();
    }

    // ---- the window's parts ----

    /// How much larger than drawn everything is, as Windows' text size says.
    pub fn scale(window: &Window) -> f32 {
        f32::from(window.rem_size()) / REM
    }

    /// Of the window, in the lengths of `u`.
    pub fn width(window: &Window) -> f32 {
        f32::from(window.viewport_size().width) / Self::scale(window)
    }

    /// How wide words of the usual size are, in the lengths of `u`.
    pub fn text_width(text: &str, weight: FontWeight, window: &Window) -> f32 {
        let scale = Self::scale(window);
        let run = TextRun { len: text.len(), font: ui_font(weight), ..Default::default() };
        let line = window.text_system().shape_line(text.to_owned().into(), px(13. * scale), &[run], None);
        f32::from(line.width) / scale
    }

    pub fn height(window: &Window) -> f32 {
        f32::from(window.viewport_size().height) / Self::scale(window)
    }

    /// Where the lists of the column end, from the top of the column.
    fn list_bottom(&self, window: &Window) -> f32 {
        self.column_room(window).height - self.foot_height() - self.usage_height(window) - 1. - self.mods_height(window)
    }

    /// The same from the top of the window.
    pub fn list_end(&self, window: &Window) -> f32 {
        self.column_room(window).y + self.list_bottom(window)
    }

    /// The height of the team's part, with its heading.
    pub fn shares_height(&self, window: &Window) -> f32 {
        places::shares_height(self.settings.shares_height, &self.column_needs(), self.list_room(window))
    }

    /// For the terminals and what teammates share, together.
    pub fn list_room(&self, window: &Window) -> f32 {
        self.list_bottom(window) - LIST_TOP
    }

    pub fn is_tight(&self, window: &Window) -> bool {
        self.main_width(window) < TIGHT
    }

    /// Whether there is a line over the terminals.
    pub fn has_band(&self) -> bool {
        self.has_other_band() || self.has_star_band() || self.open.is_some() && self.has_count_band()
    }

    /// One that the question about the daily count waits behind.
    pub fn has_other_band(&self) -> bool {
        let up = || self.has_differ_band() || self.has_new_app() || self.offers() || self.untaught().is_some();
        self.open.is_some() && (matches!(self.service, Service::Down(..)) || up())
    }

    /// The height of the line over the terminals; 0 while there is none.
    pub fn band_height(&self, window: &Window) -> f32 {
        self.band_in(self.main_width(window), window)
    }

    /// The same below a title bar that is this wide.
    pub fn band_in(&self, width: f32, window: &Window) -> f32 {
        match (self.has_other_band() || self.has_star_band(), width < TIGHT) {
            (false, _) if self.has_band() => self.count_height(window),
            (false, _) => 0.,
            (true, false) => BAND_HEIGHT,
            (true, true) => TALL_BAND_HEIGHT,
        }
    }

    /// The panes' area, in pixels from their own corner: panels of mods take off some of it.
    pub fn panes_area(&self, window: &Window) -> Rect {
        let left = self.dock(window).1;
        let whole = |v: f32| (v * Self::scale(window)).clamp(1., 60_000.) as u16;
        Rect { x: 0, y: 0, width: whole(left.width), height: whole(left.height) }
    }

    /// The panes on the screen and where they are.
    pub fn places(&self, window: &Window) -> Vec<(PaneId, Rect)> {
        let area = self.panes_area(window);
        self.drawn_in.set((area, Self::scale(window)));
        let Some(tab) = self.open.as_ref().and_then(|o| o.layout.active()) else { return Vec::new() };
        match self.alone {
            Some(pane) => vec![(pane, area)],
            None => panes::places(tab, area),
        }
    }

    /// Between two panes, in pixels, as the chosen design says.
    pub fn gap(&self) -> f32 {
        self.mods.design().map_or(0., |design| design.panes.gap)
    }

    // ---- commands ----

    /// Whether a command makes sense now.
    pub fn possible(&self, command: Command) -> bool {
        let needs = TABLE.iter().find(|e| e.command == command).map_or(Needs::Nothing, |e| e.needs);
        match needs {
            _ if command == Command::ContinueAll => self.some_left(),
            _ if command == Command::TakeBack => self.can_take_back(),
            // A single one has its own button.
            _ if command == Command::CloseEndedTabs => self.ended_tabs().len() > 1,
            Needs::Nothing if command == Command::CutBrowsers => self.may_cut(),
            Needs::Nothing => true,
            _ if self.open.is_none() && needs == Needs::Project => false,
            Needs::Project => match (command, &self.open) {
                (Command::MoveTab(side), Some(open)) => self.beside_tab(open.layout.active_tab, side).is_some(),
                (Command::CarryPane, Some(open)) => open.layout.active().is_some_and(|tab| self.can_carry(Panes::One(tab.focus))),
                (Command::CarryTab, Some(open)) => open.layout.active().is_some_and(|tab| self.can_carry(Panes::Tab(tab.focus))),
                (Command::PinTab, Some(open)) => {
                    open.layout.active().is_some_and(|tab| self.turns_pin(Panes::Tab(tab.focus)).is_some())
                }
                (Command::OwnTab | Command::MovePane(_), Some(open)) => {
                    open.layout.active().is_some_and(|tab| self.can_move(command, tab.focus))
                }
                (Command::MoveProject(side), Some(open)) => self.beside_project(&open.key, side).is_some(),
                _ => true,
            },
            Needs::Terminal => self.current().is_some_and(|id| self.terminal(&id).is_some()),
        }
    }

    pub fn remote(&self) -> Option<&RemoteStatus> {
        self.look.remote.as_ref()
    }

    /// By its key. The settings, which name the keys for the size of the text, stay open.
    pub fn run_by_key(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::LargerText => self.grow_text(1, cx),
            Command::SmallerText => self.grow_text(-1, cx),
            _ => self.run(command, window, cx),
        }
    }

    pub fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        // One gesture, whatever is open and whoever is there.
        if command == Command::CutBrowsers {
            return self.cut_everybody(window, cx);
        }
        if !self.possible(command) {
            return;
        }
        // A terminal that a file of the changes covers is not acted on unseen: the file goes first, and
        // what closes, closes only that.
        if self.changes.as_ref().is_some_and(|changes| changes.is_read()) && (command.is_for_terminal() || command.is_for_tab()) {
            self.leave_changed_file(window, cx);
            if matches!(command, Command::CloseTab | Command::ClosePane) {
                return;
            }
        }
        self.close_visits(window, cx);
        self.close_choice(window, cx);
        if self.overlay.is_some() && self.over_the_terminals().is_none() {
            self.finish_dialog(window, cx);
        }
        let was_open = self.overlay.take().is_some();
        // Its field is gone, and what is carried gives the keyboard back to whatever had it.
        // A pinned tab that is not closed leaves it there, too.
        let leaves_it = matches!(command, Command::ClosePane | Command::CloseTab | Command::ToBackground | Command::PinTab);
        if was_open && (leaves_it || matches!(command, Command::CarryPane | Command::CarryTab)) {
            self.focus_terminal(window, cx);
        }
        cx.notify();
        if command.is_for_terminal()
            && let Some(id) = self.current()
        {
            return self.run_for(command, &id, window, cx);
        }
        match command {
            Command::Commands => self.open_palette(window, cx),
            Command::NextWaiting => self.next_waiting(window, cx),
            Command::NewTerminal => self.open_new_terminal(Place::Tab, window, cx),
            Command::NewShellTab => self.start(shell_choice(), Place::Tab, window, cx),
            // In a pane without a terminal.
            Command::ClosePane => self.close_pane(window, cx),
            Command::CarryPane => {
                if let Some(spot) = self.spot_of_focus() {
                    self.carry(Thing::Pane(spot), window, cx);
                }
            }
            Command::OwnTab | Command::MovePane(_) => {
                if let Some(pane) = self.spot_of_focus().and_then(|spot| spot.pane()) {
                    self.move_pane(command, pane, window, cx);
                }
            }
            Command::Find => {
                self.say(t(cx, "find.no_terminal"), None, false, cx);
                self.focus_terminal(window, cx);
            }
            Command::MoveProject(side) => {
                if let Some(path) = self.open.as_ref().map(|open| open.path.clone()) {
                    self.move_project(&path, side, window, cx);
                }
            }
            Command::RenameTab | Command::CloseTab | Command::CarryTab | Command::PinTab | Command::MoveTab(_) => {
                let tab = self.open.as_ref().map(|open| open.layout.active_tab);
                if let Some(spot) = tab.and_then(|index| self.spot_of_tab(index)) {
                    self.run_for_tab(command, spot, window, cx);
                }
            }
            Command::CloseEndedTabs => self.close_ended_tabs(window, cx),
            Command::ContinueAll => self.continue_all(window, cx),
            Command::TakeBack => self.take_back(None, window, cx),
            Command::NextTab => self.turn_tab(1, window, cx),
            Command::PreviousTab => self.turn_tab(-1, window, cx),
            Command::GoToTab(n) => self.go_to_tab(usize::from(n), window, cx),
            Command::Focus(side) => self.move_focus(side, window, cx),
            Command::Grow(side) => {
                let by = if matches!(side, Side::Right | Side::Down) { 40 } else { -40 };
                if let Some(open) = &mut self.open
                    && let Some(pane) = open.layout.active().map(|tab| tab.focus)
                {
                    open.layout.resize(pane, by);
                    self.save_layout(window, cx);
                }
            }
            Command::FocusTree => {
                self.show_column(window, cx);
                let (here, rows) = (self.current(), self.tree_rows());
                let at = rows.iter().position(|row| match row {
                    Row::Terminal(Terminal { id, .. }) | Row::Ended(Ended { id, .. }) => Some(id) == here.as_ref(),
                    _ => false,
                });
                // One without a row is in this workspace.
                let open = self.open.as_ref().map(|open| open.key.as_str());
                let heading = |row: &Row| matches!(row, Row::Project { project, .. } if Some(project.key.as_str()) == open);
                let at = at.or_else(|| rows.iter().position(heading));
                self.put_tree_at(at.unwrap_or(0), &rows);
                window.focus(&self.tree_focus.clone(), cx);
            }
            Command::ToggleColumn => {
                if self.has_room(&Peeked::Column, window) {
                    self.set(window, cx, |s| s.column = !s.column);
                    self.end_peek(window, cx);
                } else {
                    // What its owner chose stays for a larger window.
                    let covers = self.column_covers(window);
                    self.end_peek(window, cx);
                    self.column_over = !covers;
                }
                self.focus_terminal(window, cx);
            }
            Command::UsualPlaces => self.usual_places(window, cx),
            Command::OpenProject => self.open_project_field(window, cx),
            Command::Questions => self.open_questions(None, window, cx),
            Command::Team => self.open_team(None, window, cx),
            Command::Settings => self.open_settings(window, cx),
            Command::Changes => self.toggle_changes(window, cx),
            Command::LargerText => self.grow_text(1, cx),
            Command::SmallerText => self.grow_text(-1, cx),
            _ => {}
        }
    }

    /// Does something to one terminal: that one, whatever has the keyboard or is in front by now.
    pub fn run_for(&mut self, command: Command, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let needs_it_running = !matches!(
            command,
            Command::ClosePane
                | Command::Find
                | Command::PinLine
                | Command::Places
                | Command::Copy
                | Command::Pin
                | Command::CarryPane
                | Command::OwnTab
                | Command::MovePane(_)
        );
        if needs_it_running && self.terminal(id).is_none() {
            self.say(t(cx, "told.gone"), None, true, cx);
            return self.focus_terminal(window, cx);
        }
        match command {
            Command::RenameTerminal => self.open_rename(id, window, cx),
            Command::Describe => self.open_describe(id, window, cx),
            Command::Share => self.open_share(id, window, cx),
            Command::Pin => self.turn_pin(id, window, cx),
            Command::EndProgram => self.open_end(id, window, cx),
            Command::ClosePane => self.close_pane_of(id, window, cx),
            Command::CarryPane => {
                if let Some(spot) = self.spot_of(id) {
                    self.carry(Thing::Pane(spot), window, cx);
                }
            }
            Command::OwnTab | Command::MovePane(_) => {
                if let Some(pane) = self.spot_of(id).and_then(|spot| spot.pane()) {
                    self.move_pane(command, pane, window, cx);
                }
            }
            Command::ToBackground => {
                if let Some(spot) = self.spot_of(id) {
                    self.close_now(&spot, Part::Pane, window, cx);
                }
            }
            Command::Find => self.open_find(id, window, cx),
            Command::EarlierPrompt | Command::LaterPrompt => {
                if let Some((view, _)) = self.views.get(id) {
                    view.update(cx, |view, cx| view.step_prompt(command == Command::EarlierPrompt, cx));
                }
                self.focus_terminal(window, cx);
            }
            Command::PinLine => {
                if let Some((view, _)) = self.views.get(id) {
                    view.update(cx, |view, cx| {
                        if let Some(row) = view.line_to_pin(None) {
                            view.turn_line_pin(row, cx);
                        }
                    });
                }
                self.focus_terminal(window, cx);
            }
            Command::Places => {
                self.focus_terminal(window, cx);
                let at = self.views.get(id).map(|(view, _)| view.read(cx).place().0).unwrap_or_default();
                self.open_places(id, at, window, cx);
            }
            Command::Copy | Command::Paste => {
                if let Some(view) = self.views.get(id).map(|(view, _)| view.clone()) {
                    view.update(cx, |v, cx| {
                        if command == Command::Paste {
                            v.paste(cx);
                        } else {
                            v.copy(cx);
                        }
                    });
                }
                self.focus_terminal(window, cx);
            }
            Command::SplitRight | Command::SplitBelow | Command::Alone => {
                let Some(spot) = self.spot_of(id).filter(|spot| self.to_front(spot)) else { return };
                match command {
                    Command::SplitRight => self.start(shell_choice(), Place::Right, window, cx),
                    Command::SplitBelow => self.start(shell_choice(), Place::Below, window, cx),
                    _ => {
                        self.alone = if self.alone.is_some() { None } else { spot.pane() };
                        self.arrange(window, cx);
                        self.focus_terminal(window, cx);
                    }
                }
            }
            _ => self.run(command, window, cx),
        }
    }

    pub fn run_for_tab(&mut self, command: Command, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::RenameTab => self.open_rename_tab(spot, window, cx),
            Command::CarryTab => self.carry(Thing::Tab(spot), window, cx),
            Command::PinTab => self.turn_tab_pin(&spot, window, cx),
            Command::MoveTab(side) => {
                if let Some((from, to)) = self.tab_at(&spot).and_then(|at| Some((at, self.beside_tab(at, side)?))) {
                    self.put_tab(from, to, window, cx);
                }
            }
            Command::ToBackground => self.close_now(&spot, Part::Tab, window, cx),
            _ => self.close_tab_of(spot, window, cx),
        }
    }

    fn show_column(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_room(&Peeked::Column, window) {
            self.column_over = true;
        } else if !self.settings.column {
            self.open_peek(Peeked::Column, cx);
        }
    }

    fn turn_tab(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &self.open else { return };
        let count = open.layout.tabs.len() as isize;
        if count > 1 {
            let next = (open.layout.active_tab as isize + by).rem_euclid(count);
            self.go_to_tab(next as usize, window, cx);
        }
    }

    fn move_focus(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let area = self.panes_area(window);
        let direction = match side {
            Side::Left => Direction::Left,
            Side::Right => Direction::Right,
            Side::Up => Direction::Up,
            Side::Down => Direction::Down,
        };
        self.alone = None;
        if let Some(open) = &mut self.open {
            open.layout.move_focus(direction, area);
        }
        self.save_layout(window, cx);
        self.arrange(window, cx);
        self.focus_terminal(window, cx);
    }

    pub fn cut_browsers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(Request::RemoteSet { on: false }, window, cx, |this, reply, _, cx| {
            let Response::RemoteOff(cut) = reply else { return };
            let text = if !cut.saved {
                t(cx, "remote.off_not_saved")
            } else if cut.typed_in.is_empty() {
                t(cx, "remote.off")
            } else {
                tf(cx, "remote.off_typed", &[("names", &cut.typed_in.join(", "))])
            };
            this.say(text, None, !cut.saved, cx);
        });
    }
}

pub fn folder_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// What a refusal says to people.
pub fn refusal(code: &str, cx: &gpui::App) -> SharedString {
    if code == "no_answer" {
        return t(cx, "refused.no_answer");
    }
    if code == "not_found" {
        return t(cx, "told.gone");
    }
    if let Some(key) = weavr_app_model::sealed::refused(code) {
        return t(cx, key);
    }
    match REFUSALS.iter().find(|(known, _)| code.starts_with(known)) {
        Some((_, key)) => t(cx, key),
        // Its word is the server's, not ours: it is not shown.
        None if code.starts_with("server:") => t(cx, "refused.relay"),
        None => tf(cx, "refused.other", &[("code", code)]),
    }
}

pub fn shell_choice() -> Choice {
    weavr_app_model::launch::shell()
}

fn sample(agent: &StageView) -> Sample {
    Sample { id: agent.session_id.clone(), agent: agent.name.clone(), stage: agent.stage, background: agent.background.clone() }
}

/// The one chosen in the settings, else the one asked for (`WEAVR_LANG`, as for the commands),
/// else that of the system.
pub fn language(settings: &Settings, wanted: Option<&str>, system: &str) -> Lang {
    let wanted = wanted.filter(|name| !name.is_empty());
    settings.language.unwrap_or_else(|| Lang::from_system(wanted.unwrap_or(system)))
}

fn link_colours(cx: &gpui::App) -> LinkColours {
    let theme = &cx.global::<Style>().theme;
    LinkColours { text: theme.text, behind: theme.screen, dark: theme.dark }
}

pub fn style_for(settings: &Settings, appearance: gpui::WindowAppearance) -> Style {
    use gpui::WindowAppearance::{Dark, VibrantDark};
    let dark = match settings.look {
        Colours::System => matches!(appearance, Dark | VibrantDark),
        Colours::Dark => true,
        Colours::Light => false,
    };
    let lang = language(settings, std::env::var("WEAVR_LANG").ok().as_deref(), &sys_locale::get_locale().unwrap_or_default());
    Style::new(dark, lang, settings.text_size)
}

/// Pixels from the numbers of the layout.
pub fn at(rect: Rect) -> gpui::Bounds<gpui::Pixels> {
    let p = |v: u16| px(f32::from(v));
    gpui::Bounds::new(gpui::point(p(rect.x), p(rect.y)), gpui::size(p(rect.width), p(rect.height)))
}
