//! A made-up service behind a window, for the tests of the window.
#![allow(dead_code)]
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Entity, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use weavr_app::link::{Attach, End, Ends, Link, Look, Screen, Send, Update};
use weavr_app::ui::shell::{Shell, now_ms, style_for};
use weavr_app_model::settings::Settings;
use weavr_app_model::text::Lang;
use weavr_client::{
    Account, AccountView, CONTRACT, CountView, GoingOnView, KnownPerson, LinkState, OtherTool, PairCode, RelayError,
    RemoteStatus, Request, Response, SessionView, ShownCommands, StageView, TalkList, TalkSign, TalkState, TalkView, UpdateView,
    WentOn, WorkspaceView,
};
use weavr_types::{Continues, Layout, SessionId, SessionState, SplitDir, Stage, Work, workspace_key};

/// 8 × 5, as weavr.dev writes a picture anew.
pub const PNG: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x08\x00\x00\x00\x05\x08\x02\x00\x00\x00\xf7\xf3\x3a\x02\x00\x00\x00\x15\x49\x44\x41\x54\x78\xda\x63\x14\xa9\xc8\x63\xc0\x06\x98\x18\x70\x00\x2a\x4a\x00\x00\x7a\xb2\x01\x04\x25\x04\x7a\x07\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

/// The file the app keeps its settings in, gone with the test.
pub struct Leftover(PathBuf);

impl Drop for Leftover {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_file(weavr_app::ui::unsent::file_beside(&self.0));
        let _ = std::fs::remove_file(weavr_app::ui::talk::given_file(&self.0));
        let _ = std::fs::remove_file(weavr_app::ui::star::file_beside(&self.0));
    }
}

pub struct Fake {
    _settings: Leftover,
    pub ends: Ends,
    pub updates: UnboundedSender<Update>,
    pub layouts: Vec<(PathBuf, Layout)>,
    /// Counts the changes of layouts, whoever makes them.
    pub revision: u64,
    /// Sessions that ended and whose last screen is there.
    pub ended: Vec<SessionView>,
    /// The code with which it refuses to start something again or to note that an answer was read.
    pub refuse: Option<&'static str>,
    /// Whether what stopped with it goes on by itself when the app wants that, and which cannot.
    pub goes_on: bool,
    pub cannot_go_on: Vec<String>,
    /// Those it has tried where nobody looks: once each.
    tried: Vec<String>,
    /// Where something goes on, what, and what an agent there does; `None`: it cannot tell.
    pub going: Option<Vec<(u8, &'static str, Option<Stage>)>>,
    /// The agents without an adapter on its computer; `None`: it does not know the request.
    pub other_tools: Option<Vec<OtherTool>>,
    /// Whether it refuses a question to a teammate, and what it says to one instead.
    pub refuse_ask: bool,
    pub unreadable: Option<serde_json::Value>,
    pub look: Look,
    pub asked: Vec<Request>,
    /// Who is in the team beside Can, who owns it.
    pub members: Vec<&'static str>,
    pub attached: Vec<Attach>,
    /// Nothing can be attached to now.
    pub no_views: bool,
    /// The screens of the views that are attached.
    there: Vec<Arc<Screen>>,
    /// Each size that a view told, and of which terminal.
    sizes: Vec<(String, (u16, u16))>,
    /// What was typed into each terminal since a test looked.
    typed: HashMap<String, Vec<u8>>,
    /// What it says to somebody who waits for a login, one after the other; then that it still waits.
    pub logins: Vec<Response>,
    /// The accounts that are kept beside the active one; `None`: it is from before them.
    pub kept: Option<Vec<AccountView>>,
    /// What the relay says to everything about teams, instead of an answer.
    pub relay: Option<RelayError>,
    /// What teammates share with Can.
    pub shared: serde_json::Value,
    /// What Can asked them, the newest first.
    pub sent: Vec<serde_json::Value>,
    /// What it knows of newer versions.
    pub newer: UpdateView,
    /// The background work it can tell about, by its id.
    pub works: HashMap<String, Work>,
    /// The daily count; `None`: it does not know it.
    pub count: Option<CountView>,
    /// The question was shown on this computer.
    pub question_shown: bool,
    /// The code with which it refuses an answer to it.
    pub refuse_answer: Option<&'static str>,
    /// The people whose computers it knows. It says nothing of them unless it encrypts messages.
    pub people: Vec<KnownPerson>,
    /// What it says of a member besides, by the name in `members`: another login, or how the server
    /// calls them now.
    pub about_member: HashMap<&'static str, serde_json::Value>,
    /// The code with which it refuses to share, and that for taking a computer out of the account.
    pub refuse_grant: Option<&'static str>,
    pub refuse_removal: Option<&'static str>,
    /// It does not know the request for them.
    pub no_computers: bool,
    /// The code with which it refuses it.
    pub refuse_computers: Option<&'static str>,
    /// The switch for the history bar, and whether the person set the variable; `None`: it does not
    /// know it.
    pub history: Option<(bool, bool)>,
    pub refuse_history: Option<&'static str>,
    /// The switch that keeps the computer awake: on, now, possible.
    pub awake: Option<(bool, bool, bool)>,
    pub refuse_awake: Option<&'static str>,
    /// How each agent is started; `None`: as from a service with none (`adapter-20`).
    pub entries: Option<weavr_client::AgentEntries>,
    pub tokens: weavr_client::TokenCounts,
    /// What the shell says of a command, by its name.
    pub commands: Vec<(String, weavr_client::ReadCommand)>,
    /// The servers, as the service saw them last.
    pub servers: Vec<weavr_client::ServerView>,
    /// The work that starts at a set time.
    pub jobs: Vec<weavr_client::JobView>,
    /// What agents published, and what was decided about it.
    pub artifacts: (weavr_client::ArtifactSettings, Vec<weavr_client::ArtifactView>),
    /// The chats, by the id of their session, whole.
    pub chats: HashMap<String, weavr_client::ChatView>,
    /// Whoever waits for news of a chat.
    waits: Vec<Held>,
    /// The code with which it refuses to change between terminal and chat.
    pub refuse_view: Option<&'static str>,
    /// What the tools say about their limits.
    pub usage: Vec<weavr_client::ToolUsage>,
    /// The versions of the tools.
    pub versions: Vec<weavr_client::ToolVersion>,
    /// "Tell that I read"; `None`: it does not lock messages.
    pub tells_read: Option<bool>,
    pub refuse_tells_read: Option<&'static str>,
}

/// A request whose answer comes when the test says so.
pub struct Held {
    pub request: Request,
    answer: tokio::sync::oneshot::Sender<Result<Response, String>>,
}

impl Held {
    pub fn answer(self, reply: Response, cx: &mut VisualTestContext) {
        let _ = self.answer.send(Ok(reply));
        cx.run_until_parked();
    }

    /// As the service does it otherwise.
    pub fn go_on(self, fake: &mut Fake, cx: &mut VisualTestContext) {
        let reply = fake.reply(&self.request);
        self.answer(reply, cx);
        fake.run(cx);
    }
}

/// A chat at rest with these pieces.
pub fn said(revision: u64, pieces: &[weavr_types::ChatPiece]) -> weavr_client::ChatView {
    let item = |(number, piece): (u64, &weavr_types::ChatPiece)| weavr_types::ChatItem { number, piece: piece.clone() };
    weavr_client::ChatView {
        context: None,
        session_id: String::new(),
        name: "Claude Code".into(),
        state: weavr_types::ChatState::Idle,
        mode: weavr_types::ChatMode::Ask,
        modes: Vec::new(),
        all_modes: Vec::new(),
        stops: false,
        question: None,
        items: (0..).zip(pieces).map(item).collect(),
        first: 0,
        revision,
        more: false,
    }
}

pub fn id(n: u8) -> String {
    format!("ses_{n:032x}")
}

pub fn account(login: &str, account_id: &str) -> Account {
    let text = |s: &str| s.to_owned();
    Account {
        server: text("https://weavr.example"),
        account_id: text(account_id),
        login: text(login),
        device_id: format!("dev_of_{account_id}"),
        device_name: text("desk"),
        team: None,
    }
}

/// An account that is on this computer and not the active one.
pub fn kept(login: &str) -> AccountView {
    let (id, server) = (format!("here_{login}"), "https://weavr.example".to_owned());
    AccountView { id, login: login.into(), server, active: false, login_needed: false }
}

pub fn session(n: u8, alias: &str, project: &str) -> SessionView {
    SessionView {
        id: id(n),
        alias: alias.into(),
        workspace: project.into(),
        state: SessionState::Running,
        started_at_ms: i64::from(n),
        exit_code: None,
        pid: None,
        unplaced: false,
        chat: false,
        description: None,
        program: None,
        args: Vec::new(),
        continues: None,
        left: false,
        started_by: None,
        home: None,
        ended_at_ms: None,
    }
}

impl Fake {
    pub fn project(&mut self, path: &str, layout: Layout, used: i64) {
        self.look.workspaces.push(WorkspaceView {
            path: path.into(),
            title: None,
            tabs: 1,
            sessions_running: 0,
            updated_at_ms: used,
            place: None,
        });
        self.layouts.push((path.into(), layout));
    }

    pub fn reply(&mut self, request: &Request) -> Response {
        let find = |path: &PathBuf| workspace_key(path);
        match request {
            Request::OpenWorkspace { path, go_on, unseen, .. } => {
                let at = self.layouts.iter().position(|(p, _)| find(p) == find(path));
                if *unseen && at.is_none() {
                    return Response::NotFound;
                }
                let at = at.unwrap_or_else(|| {
                    self.layouts.push((path.clone(), Layout::new(None)));
                    self.layouts.len() - 1
                });
                let mut away = go_on.clone().filter(|_| self.goes_on);
                if let Some(away) = away.as_mut().filter(|_| *unseen) {
                    away.extend(self.tried.iter().cloned());
                }
                let went_on = away.map(|away| self.go_on(at, &away)).unwrap_or_default();
                if *unseen {
                    self.tried.extend(went_on.iter().filter(|one| one.refused.is_some()).map(|one| one.old.clone()));
                }
                let (path, layout) = self.layouts[at].clone();
                let (sessions, revision) = (self.ended.clone(), self.revision);
                Response::Workspace { path, layout: Box::new(layout), sessions, revision, went_on }
            }
            Request::SaveLayout { revision, .. } if *revision != Some(self.revision) => {
                Response::Error { code: "layout_changed".into() }
            }
            Request::SaveLayout { path, layout, knows_pins, .. } => {
                let at = self.layouts.iter().position(|(p, _)| find(p) == find(path)).unwrap();
                let mut layout = layout.clone();
                if !knows_pins {
                    layout.keep_pins_of(&self.layouts[at].1);
                }
                self.layouts[at].1 = layout;
                self.revision += 1;
                Response::LayoutSaved { revision: self.revision }
            }
            Request::StartSession { alias, cwd, program, args, .. } => {
                let n = 100 + self.look.sessions.len() as u8;
                let mut new = session(n, alias.as_deref().unwrap_or("cmd"), &cwd.display().to_string());
                (new.program, new.args) = (program.clone(), args.clone());
                self.look.sessions.push(new.clone());
                Response::Session { session: Box::new(new) }
            }
            Request::AgentTools if self.other_tools.is_some() => Response::AgentTools {
                answering: Vec::new(),
                added: Vec::new(),
                broken: Vec::new(),
                starting: Vec::new(),
                others: self.other_tools.clone().unwrap(),
            },
            Request::StartAgent { .. } if self.refuse.is_some() => Response::Error { code: self.refuse.unwrap().into() },
            Request::StartAgent { tool, alias, cwd, .. } => {
                let before = self.asked.iter().filter(|asked| matches!(asked, Request::StartAgent { .. })).count();
                let new = session(150 + before as u8, alias.as_deref().unwrap_or(tool), &cwd.display().to_string());
                self.look.sessions.push(new.clone());
                Response::Session { session: Box::new(new) }
            }
            Request::StartEntry { .. } if self.refuse.is_some() => Response::Error { code: self.refuse.unwrap().into() },
            Request::StartEntry { entry, alias, cwd, .. } => {
                let before = self.asked.iter().filter(|asked| matches!(asked, Request::StartEntry { .. })).count();
                let new = session(180 + before as u8, alias.as_deref().unwrap_or(entry), &cwd.display().to_string());
                self.look.sessions.push(new.clone());
                Response::Session { session: Box::new(new) }
            }
            Request::SharesHere => Response::Shares { shares: self.look.shares.clone() },
            Request::StartAgain { .. } if self.refuse.is_some() => Response::Error { code: self.refuse.unwrap().into() },
            Request::StartAgain { session: ended, .. } => {
                let mut all = self.ended.iter().chain(&self.look.sessions);
                let Some(there) = all.find(|s| s.id == *ended) else { return Response::NotFound };
                let id = id(100 + self.look.sessions.len() as u8);
                let new = SessionView { id, state: SessionState::Running, continues: None, left: false, ..there.clone() };
                self.look.sessions.push(new.clone());
                Response::Session { session: Box::new(new) }
            }
            Request::Rename { alias, .. } if alias.contains(' ') => Response::Error { code: "invalid_alias".into() },
            Request::GoingOn { sessions } => {
                let Some(going) = &self.going else { return Response::Error { code: "invalid_request".into() } };
                let of = |n: &u8| sessions.is_empty() || sessions.contains(&id(*n));
                let one = |(n, what, stage): &(u8, &str, Option<Stage>)| GoingOnView {
                    session_id: id(*n),
                    alias: self.look.sessions.iter().find(|s| s.id == id(*n)).unwrap().alias.clone(),
                    what: (*what).into(),
                    stage: *stage,
                    agent: stage.is_some(),
                };
                Response::GoingOn { sessions: going.iter().filter(|(n, ..)| of(n)).map(one).collect() }
            }
            Request::Terminate { .. } if self.refuse.is_some() => Response::Error { code: self.refuse.unwrap().into() },
            Request::Terminate { target } => {
                let Some(at) = self.look.sessions.iter().position(|s| s.id == *target) else { return Response::NotFound };
                let session = SessionView { state: SessionState::Exited, ..self.look.sessions.remove(at) };
                Response::Session { session: Box::new(session) }
            }
            Request::Rename { .. } => Response::Session { session: Box::new(self.look.sessions[0].clone()) },
            Request::Teams => match &self.relay {
                Some(error) => Response::RelayRefused { error: error.clone() },
                None => Response::Teams {
                    teams: vec![json!({"id": "team_1", "name": "Shop", "role": "owner"})],
                    active: Some("team_1".into()),
                },
            },
            Request::TeamMembers { .. } => {
                let account = |login: &str| if login == "Can" { "acc_1".to_owned() } else { format!("acc_{login}") };
                let member = |login: &str, role: &str| json!({"login": login, "role": role, "account_id": account(login)});
                let other = |login: &&'static str| {
                    let mut one = member(login, "member");
                    let more = self.about_member.get(login).and_then(|more| more.as_object()).cloned();
                    one.as_object_mut().unwrap().extend(more.unwrap_or_default());
                    one
                };
                let others = self.members.iter().map(other);
                Response::Json { value: std::iter::once(member("Can", "owner")).chain(others).collect() }
            }
            Request::TeamInvite { .. } => {
                Response::TeamInvited { invite: json!({}), link: "https://weavr.example/join/abc".into() }
            }
            Request::TalkSend { .. } | Request::TalkCommands { .. } if self.refuse.is_some() => {
                Response::Error { code: self.refuse.unwrap().into() }
            }
            Request::TeamSessions => Response::Json { value: self.shared.clone() },
            Request::Conversation { .. } if self.refuse.is_some() => Response::Error { code: self.refuse.unwrap().into() },
            Request::Conversation { request_id } => {
                let sent = self.sent.iter_mut().find(|s| s["request_id"] == request_id.as_str()).unwrap();
                sent["unread"] = json!(false);
                Response::Json { value: sent.clone() }
            }
            Request::AskRemote { .. } if self.refuse_ask => Response::Error { code: "not_linked".into() },
            Request::AskRemote { .. } if self.unreadable.is_some() => Response::Json { value: self.unreadable.take().unwrap() },
            Request::AskRemote { owner, alias, text, .. } => {
                let sent = json!({"request_id": "req_9", "owner": owner, "alias": alias, "question": text, "status": "sending"});
                self.sent.insert(0, sent.clone());
                Response::Json { value: sent }
            }
            Request::CancelRequest { .. } => {
                self.sent[0]["status"] = json!("cancelled");
                Response::Json { value: self.sent[0].clone() }
            }
            // What could be installed is only in the answer to a look.
            Request::UpdateStatus { look: true } => Response::Update(Box::new(self.newer.clone())),
            Request::UpdateStatus { .. } | Request::UpdateNow | Request::UpdateAutomatic { .. } => {
                Response::Update(Box::new(UpdateView { available: None, app_available: None, ..self.newer.clone() }))
            }
            Request::CountStatus | Request::CountAsk | Request::CountAnswer { .. } | Request::CountApp { .. } => {
                self.reply_about_count(request)
            }
            Request::Grant { .. } if self.refuse_grant.is_some() => Response::Error { code: self.refuse_grant.unwrap().into() },
            Request::DeviceRemove { .. } if self.refuse_removal.is_some() => {
                Response::Error { code: self.refuse_removal.unwrap().into() }
            }
            Request::ChatOpen { .. } | Request::ChatClose { .. } if self.refuse_view.is_some() => {
                Response::Error { code: self.refuse_view.unwrap().into() }
            }
            Request::ChatOpen { target, .. } => self.changes_view(target, true),
            Request::ChatClose { target, .. } => self.changes_view(target, false),
            Request::ChatRead { target, after, .. } => self.read_chat(target, *after),
            Request::ChatSay { .. }
            | Request::ChatAnswer { .. }
            | Request::ChatMode { .. }
            | Request::ChatStop { .. }
            | Request::ChatModel { .. }
            | Request::ChatEffort { .. } => Response::Json { value: serde_json::Value::Null },
            Request::ChatOffers { .. } => {
                let command = |name: &str, about: &str| weavr_types::ChatCommand {
                    name: name.into(),
                    about: about.into(),
                    hint: String::new(),
                };
                let model = |id: &str, name: &str| weavr_types::ChatModel {
                    id: id.into(),
                    name: name.into(),
                    efforts: if id == "opus" { vec!["low".into(), "high".into()] } else { Vec::new() },
                };
                Response::ChatOffers(Box::new(weavr_client::ChatOffers {
                    commands: vec![command("compact", "Shorten"), command("özet", "Sum up")],
                    models: vec![model("opus", "Opus"), model("haiku", "Haiku")],
                    model: None,
                    efforts: vec!["low".into(), "high".into()],
                    effort: Some("low".into()),
                }))
            }
            Request::ToolVersions => Response::ToolVersions { tools: self.versions.clone() },
            Request::TokenCounts { .. } => Response::TokenCounts { all: Box::new(self.tokens.clone()) },
            Request::CountTokens { entry, on } => {
                let one = self.tokens.entries.iter_mut().find(|one| one.id == *entry).unwrap();
                one.on = *on;
                if !on {
                    one.days.clear();
                }
                Response::TokenCounts { all: Box::new(self.tokens.clone()) }
            }
            Request::Usage { .. } => Response::Usage { tools: self.usage.clone() },
            Request::AgentEntries
            | Request::AgentEntrySet { .. }
            | Request::AgentEntryRemove { .. }
            | Request::AgentEntriesAll { .. } => {
                let Some(all) = &mut self.entries else { return Response::Error { code: "unsupported_request".into() } };
                match request {
                    Request::AgentEntrySet { entry } if entry.id.is_empty() => {
                        let of = all.entries.iter().position(|one| one.entry.tool == entry.tool).unwrap();
                        let mut new = all.entries[of].clone();
                        (new.entry, new.own) = ((**entry).clone(), true);
                        new.entry.id = format!("own-{}", all.entries.len());
                        all.entries.insert(of + 1, new);
                    }
                    Request::AgentEntrySet { entry } => {
                        let one = all.entries.iter_mut().find(|one| one.entry.id == entry.id).unwrap();
                        one.entry = (**entry).clone();
                        one.all = one.entry.may == Some(weavr_types::ChatMode::All);
                    }
                    Request::AgentEntryRemove { id } => all.entries.retain(|one| one.entry.id != *id),
                    Request::AgentEntriesAll { may, first } => (all.may, all.first) = (*may, first.clone()),
                    _ => {}
                }
                Response::AgentEntries { all: Box::new(all.clone()) }
            }
            Request::ShellCommandRead { name } => match self.commands.iter().find(|(known, _)| known == name) {
                Some((_, command)) => Response::ShellCommand { command: Box::new(command.clone()) },
                None => Response::Error { code: "no_such_shell_command".into() },
            },
            Request::Servers | Request::ServerSet { .. } => {
                if let Request::ServerSet { name, on } = request {
                    let known = self.servers.iter().any(|one| one.name == *name);
                    self.servers.retain(|one| *on || one.name != *name);
                    if *on && !known {
                        self.servers.push(weavr_client::ServerView { name: name.clone(), ..Default::default() });
                    }
                }
                Response::Servers { servers: self.servers.clone() }
            }
            Request::Jobs | Request::JobSet { .. } | Request::JobDelete { .. } | Request::JobRun { .. } => {
                match request {
                    Request::JobSet { job } => match self.jobs.iter_mut().find(|one| one.id == job.id) {
                        Some(one) => *one = job.clone(),
                        None => self.jobs.push(weavr_client::JobView { id: "1".into(), ..job.clone() }),
                    },
                    Request::JobDelete { id } => self.jobs.retain(|one| one.id != *id),
                    _ => {}
                }
                Response::Jobs { jobs: self.jobs.clone() }
            }
            Request::Artifacts | Request::ArtifactsSet { .. } | Request::ArtifactPin { .. } | Request::ArtifactDelete { .. } => {
                let (kept, items) = &mut self.artifacts;
                match request {
                    Request::ArtifactsSet { settings } => *kept = settings.clone(),
                    Request::ArtifactPin { id, on } => {
                        items.iter_mut().filter(|i| i.id == *id).for_each(|i| i.pinned = *on);
                    }
                    Request::ArtifactDelete { id } => items.retain(|i| id.as_ref().is_some_and(|id| i.id != *id)),
                    _ => {}
                }
                Response::Artifacts {
                    settings: kept.clone(),
                    items: items.clone(),
                    gone: 3,
                    tools: vec![("claude-code".into(), "Claude Code".into())],
                }
            }
            Request::AwakeSet { .. } if self.refuse_awake.is_some() => {
                Response::Error { code: self.refuse_awake.unwrap().into() }
            }
            Request::Awake | Request::AwakeSet { .. } => {
                let Some((on, now, possible)) = &mut self.awake else {
                    return Response::Error { code: "unsupported_request".into() };
                };
                if let Request::AwakeSet { on: to } = request {
                    (*on, *now) = (*to, *now && *to);
                }
                Response::Awake { on: *on, now: *now, possible: *possible }
            }
            Request::HistoryBarSet { .. } if self.refuse_history.is_some() => {
                Response::Error { code: self.refuse_history.unwrap().into() }
            }
            Request::HistoryBar | Request::HistoryBarSet { .. } => {
                let Some((on, own_variable)) = &mut self.history else {
                    return Response::Error { code: "unsupported_request".into() };
                };
                if let Request::HistoryBarSet { on: to } = request {
                    *on = *to;
                }
                Response::HistoryBar { on: *on, own_variable: *own_variable }
            }
            Request::ReadNotesSet { .. } if self.refuse_tells_read.is_some() => {
                Response::Error { code: self.refuse_tells_read.unwrap().into() }
            }
            Request::ReadNotes | Request::ReadNotesSet { .. } if self.tells_read.is_some() => {
                if let Request::ReadNotesSet { on } = request {
                    self.tells_read = Some(*on);
                }
                Response::ReadNotes { on: self.tells_read.unwrap() }
            }
            Request::ReadNotes | Request::ReadNotesSet { .. } => Response::Error { code: "unsupported_request".into() },
            // Today's service answers all of these so (`conversation-10`).
            Request::TalkGiven { .. }
            | Request::Computers { .. }
            | Request::ComputerConfirm { .. }
            | Request::CodeShow { .. }
            | Request::CodeEnter { .. }
                if self.no_computers || self.look.talk.as_ref().is_none_or(|talk| talk.lines.is_none()) =>
            {
                Response::Error { code: "unsupported_request".into() }
            }
            Request::Computers { .. } if self.refuse_computers.is_some() => {
                Response::Error { code: self.refuse_computers.unwrap().into() }
            }
            Request::Computers { team } => {
                let is_me = |p: &&KnownPerson| self.look.account.as_ref().is_some_and(|a| a.account_id == p.account);
                Response::Computers { people: self.people.iter().filter(|p| team.is_some() || is_me(p)).cloned().collect() }
            }
            Request::ComputerConfirm { .. } | Request::CodeShow { .. } | Request::CodeEnter { .. } if self.refuse.is_some() => {
                Response::Error { code: self.refuse.unwrap().into() }
            }
            Request::CodeShow { .. } => {
                Response::CodeShown { code: PairCode("7K3M-Q2XV-9TBD-H4NE".into()), expires_in_secs: 300 }
            }
            Request::CodeEnter { account, .. } => {
                let account = account.clone().unwrap_or_else(|| "acc_1".into());
                let computer = json!({"device": "dev_1", "name": "Desktop", "known": "code", "has_key": true, "by_press": false});
                let login = account.trim_start_matches("acc_").to_owned();
                Response::Compared { account, login, computer: serde_json::from_value(computer).unwrap() }
            }
            Request::Work { id } => match self.works.get(id) {
                Some(work) => Response::Work { work: work.clone() },
                None => Response::NotFound,
            },
            Request::RemoteStatus {} => match &self.look.remote {
                Some(status) => Response::Remote(Box::new(status.clone())),
                None => Response::Error { code: "invalid_request".into() },
            },
            Request::RemoteNotices { .. } if self.refuse.is_some() => Response::Error { code: self.refuse.unwrap().into() },
            Request::RemoteNotices { on } => {
                self.look.remote.as_mut().unwrap().notices = Some(*on);
                Response::Saved
            }
            Request::RemoteRename { .. } => Response::Saved,
            Request::RemoteMessages { .. } if self.refuse.is_some() => Response::Error { code: self.refuse.unwrap().into() },
            Request::RemoteMessages { on, browser } => {
                let all = self.look.remote.as_mut().unwrap().browsers.iter_mut();
                all.filter(|b| browser.as_ref().is_none_or(|id| *id == b.id)).for_each(|b| b.remote_messages = Some(*on));
                Response::Saved
            }
            Request::PersonHere => Response::Json { value: serde_json::Value::Null },
            Request::Questions => match &self.look.questions {
                Some(questions) => Response::Questions { questions: questions.clone() },
                None => Response::Error { code: "invalid_request".into() },
            },
            Request::Stages => match &self.look.agents {
                Some(stages) => Response::Stages { stages: stages.clone() },
                None => Response::Error { code: "invalid_request".into() },
            },
            Request::StopDaemon if self.refuse.is_some() => Response::Error { code: self.refuse.unwrap().into() },
            Request::StopDaemon => Response::Stopped,
            Request::Logout => {
                self.look.account = None;
                Response::LoggedOut { relay: None }
            }
            Request::Accounts | Request::AccountUse { .. } | Request::AccountAdd { .. } | Request::AccountRemove { .. }
                if self.kept.is_none() =>
            {
                Response::Error { code: "unsupported_request".into() }
            }
            Request::Accounts => Response::Accounts { accounts: self.accounts() },
            Request::AccountUse { .. } | Request::AccountAdd { .. } if self.refuse.is_some() => {
                Response::Error { code: self.refuse.unwrap().into() }
            }
            Request::AccountUse { account, end_live } => self.switch(account, *end_live),
            Request::AccountAdd { .. } => Response::LoginStarted {
                login: "log_2".into(),
                user_code: "EF34-GH56".into(),
                verification_uri: "https://github.com/login/device".into(),
            },
            Request::AccountRemove { account } => {
                self.kept.as_mut().unwrap().retain(|a| a.id != *account);
                Response::LoggedOut { relay: self.relay.clone() }
            }
            Request::LoginStart { .. } if self.refuse.is_some() => Response::Error { code: self.refuse.unwrap().into() },
            Request::LoginStart { .. } => Response::LoginStarted {
                login: "log_1".into(),
                user_code: "AB12-CD34".into(),
                verification_uri: "https://github.com/login/device".into(),
            },
            Request::LoginWait { .. } if self.logins.is_empty() => Response::LoginWaiting { again_in_ms: 5000 },
            Request::LoginWait { .. } => self.logins.remove(0),
            _ => Response::Saved,
        }
    }

    /// As the service does it (`count-1`).
    fn reply_about_count(&mut self, request: &Request) -> Response {
        let refused = |code: &str| Response::Error { code: code.into() };
        let Some(view) = &mut self.count else { return refused("invalid_request") };
        let mut ask = false;
        match request {
            Request::CountAsk if view.off_because.as_deref() == Some("not_answered") => {
                ask = !std::mem::replace(&mut self.question_shown, true);
            }
            Request::CountAnswer { .. } if self.refuse_answer.is_some() => return refused(self.refuse_answer.unwrap()),
            Request::CountAnswer { question, yes: true } if *question != view.question => return refused("count_other_question"),
            Request::CountAnswer { yes, .. } => {
                let answers = view.on || matches!(view.off_because.as_deref(), Some("not_answered" | "said_no"));
                if answers {
                    (view.on, view.off_because) = (*yes, (!yes).then(|| "said_no".into()));
                }
            }
            _ => {}
        }
        Response::Count(Box::new(CountView { ask, ..view.clone() }))
    }

    /// The active account first, then those that are kept.
    pub fn accounts(&self) -> Vec<AccountView> {
        let active = self.look.account.iter().map(|a| AccountView { active: true, ..kept(&a.login) });
        active.chain(self.kept.iter().flatten().cloned()).collect()
    }

    fn switch(&mut self, to: &str, end_live: bool) -> Response {
        let refused = |code: &str| Response::Error { code: code.into() };
        let Some(at) = self.kept.iter().flatten().position(|a| a.id == to) else { return refused("account_not_found") };
        if self.kept.as_ref().unwrap()[at].login_needed {
            return refused("login_needed");
        }
        let is_live = |r: &RemoteStatus| !r.connected.is_empty() || !r.shared.is_empty();
        if !end_live && self.look.remote.as_ref().is_some_and(is_live) {
            return refused("live_now");
        }
        let goes = self.kept.as_mut().unwrap().remove(at);
        let stays = self.look.account.take().map(|a| kept(&a.login));
        self.kept.as_mut().unwrap().extend(stays);
        self.log_in_as(&goes.login, &format!("acc_{}", goes.login));
        self.look.remote = self.look.remote.take().map(|_| RemoteStatus::default());
        Response::LoggedIn { account: Box::new(self.look.account.clone().unwrap()), same: false, relay: None }
    }

    /// What stopped with the service in a project and can go on for sure, except those put away.
    fn go_on(&mut self, project: usize, away: &[String]) -> Vec<WentOn> {
        let mut went_on = Vec::new();
        for old in self.ended.clone() {
            let id = SessionId::parse(&old.id).unwrap();
            let sure = old.left && old.continues != Some(Continues::Choose);
            if !sure || away.contains(&old.id) || !self.layouts[project].1.has(&id) {
                continue;
            }
            let mut one = WentOn { old: old.id.clone(), alias: old.alias.clone(), new: None, refused: None };
            if self.cannot_go_on.contains(&old.id) {
                one.refused = Some("program_missing".into());
            } else {
                let new = SessionView {
                    id: self::id(100 + self.look.sessions.len() as u8),
                    state: SessionState::Running,
                    continues: None,
                    left: false,
                    ..old.clone()
                };
                let layout = &mut self.layouts[project].1;
                let (_, pane) = weavr_app_model::panes::tab_of(layout, &old.id).unwrap();
                layout.assign(pane, SessionId::parse(&new.id).unwrap());
                self.revision += 1;
                one.new = Some(new.id.clone());
                self.ended.retain(|s| s.id != old.id);
                // Whatever the old one had started was started by the new one from now on.
                let all = self.ended.iter_mut().chain(&mut self.look.sessions);
                all.filter(|s| s.started_by.as_ref() == Some(&old.id)).for_each(|s| s.started_by = Some(new.id.clone()));
                self.look.sessions.push(new);
            }
            went_on.push(one);
        }
        went_on
    }

    /// Logged in as Can, with a question that the core describes like this.
    pub fn question(&mut self, change: impl FnOnce(&mut serde_json::Value)) {
        let mut q = json!({"request_id": "req_1", "conversation_id": null, "grant_id": "grt_1", "source": null, "detail": null,
            "draft": null, "created_ms": 1, "automatic": false, "live": false, "queued": false, "stage": null, "from": "elif", "from_device": "desk", "session_id": id(1), "alias": "api",
            "question": "Which table holds refunds?", "status": "delivered", "way": "live",
            "expires_ms": now_ms() + 600_000, "updated_ms": 1});
        change(&mut q);
        self.look.questions = Some(vec![serde_json::from_value(q).unwrap()]);
    }

    /// What the app has written down.
    pub fn kept(&self) -> Settings {
        Settings::read(&std::fs::read_to_string(&self._settings.0).unwrap_or_default())
    }

    pub fn log_in(&mut self) {
        self.log_in_as("can", "acc_1");
    }

    pub fn log_in_as(&mut self, login: &str, account_id: &str) {
        self.look.link = Some(LinkState::Connected { since_ms: 1 });
        self.look.account = Some(account(login, account_id));
    }

    /// What teammates wrote and Can has not read, the oldest first: the writer, whether to all, the text.
    pub fn wrote(&mut self, messages: &[(&str, bool, &str)]) {
        let one = |(n, (login, to_all, text)): (usize, &(&str, bool, &str))| TalkView {
            id: format!("msg_{n}"),
            team: "team_1".into(),
            room: if *to_all { "team_1".into() } else { format!("acc_{login}") },
            login: (*login).into(),
            mine: false,
            text: (*text).into(),
            at_ms: now_ms() - 60_000,
            unread: true,
            state: TalkState::Sent,
            waits_for: Vec::new(),
            written_on: None,
            account: None,
            locked: None,
            may_run: None,
            left: Vec::new(),
            sign: None,
            tries_until_ms: None,
        };
        let revision = self.look.talk.as_ref().map_or(1, |t| t.revision + 1);
        let messages = Some(messages.iter().enumerate().map(one).collect());
        let before = self.look.talk.take().map(|t| (t.commands, t.lines, t.own_logins));
        let (commands, lines, own_logins) = before.unwrap_or_default();
        self.look.talk = Some(TalkList { revision, carried: Some(true), messages, commands, lines, own_logins });
    }

    /// How far the message at `n` came, which is the person's own.
    pub fn came(&mut self, n: usize, sign: Option<TalkSign>) {
        let talk = self.look.talk.as_mut().unwrap();
        talk.revision += 1;
        let m = &mut talk.messages.as_mut().unwrap()[n];
        (m.mine, m.sign) = (true, sign);
        // In a year that is not the one of today: then the year is said.
        m.tries_until_ms = (sign == Some(TalkSign::Late)).then_some(4_071_988_800_000);
    }

    /// A service that encrypts messages between computers: what it says about them.
    pub fn says(&mut self, lines: serde_json::Value) {
        let talk = self.look.talk.as_mut().unwrap();
        talk.revision += 1;
        talk.lines = Some(serde_json::from_value(lines).unwrap());
    }

    /// The commands that teammates show, by the login of their owner.
    pub fn shows(&mut self, commands: &[(&str, &[&str])]) {
        let of = |&(login, names): &(&str, &[&str])| ShownCommands {
            account: format!("acc_{login}"),
            names: names.iter().map(|&name| name.to_owned()).collect(),
        };
        let talk = self.look.talk.as_mut().unwrap();
        talk.revision += 1;
        talk.commands = Some(commands.iter().map(of).collect());
    }

    /// Answers until nothing is asked any more.
    pub fn run(&mut self, cx: &mut VisualTestContext) {
        loop {
            cx.run_until_parked();
            while let Ok(attach) = self.ends.attaches.try_recv() {
                self.attached.push(attach);
            }
            self.hear();
            for held in std::mem::take(&mut self.waits) {
                self.answer_when_new(held);
            }
            let Ok((request, answer)) = self.ends.asks.try_recv() else { return };
            if matches!(request, Request::ChatRead { .. }) {
                self.waits.push(Held { request, answer });
                continue;
            }
            let reply = self.reply(&request);
            self.asked.push(request);
            let _ = answer.send(Ok(reply));
        }
    }

    /// As the service does: nothing is said before there is something new.
    fn answer_when_new(&mut self, held: Held) {
        let Request::ChatRead { target, after, .. } = &held.request else { return };
        let nothing_new = self.chats.get(target).is_some_and(|chat| chat.revision == *after && *after > 0);
        if nothing_new {
            return self.waits.push(held);
        }
        let reply = self.read_chat(target, *after);
        let _ = held.answer.send(Ok(reply));
    }

    fn read_chat(&self, target: &str, _after: u64) -> Response {
        match self.chats.get(target) {
            Some(chat) => Response::Chat(Box::new(chat.clone())),
            None => Response::Error { code: "chat_over".into() },
        }
    }

    /// The agent goes on as the session after the last one.
    fn changes_view(&mut self, target: &str, chat: bool) -> Response {
        let at = self.look.sessions.iter().position(|s| s.id == target).unwrap();
        let new = id(100 + self.asked.len() as u8);
        let session = &mut self.look.sessions[at];
        (session.id, session.chat) = (new.clone(), chat);
        for stage in self.look.agents.iter_mut().flatten().filter(|a| a.session_id == target) {
            stage.session_id.clone_from(&new);
        }
        if chat {
            let whole = self.chats.remove("next").unwrap_or_else(|| said(1, &[]));
            self.chats.insert(new.clone(), weavr_client::ChatView { session_id: new, ..whole });
        } else {
            self.chats.remove(target);
        }
        Response::ChatMoved { session: Box::new(self.look.sessions[at].clone()), trouble: None }
    }

    /// Answers everything but this, and hands those back to be answered later.
    pub fn hold(&mut self, what: impl Fn(&Request) -> bool, cx: &mut VisualTestContext) -> Vec<Held> {
        let mut held = Vec::new();
        cx.run_until_parked();
        while let Ok((request, answer)) = self.ends.asks.try_recv() {
            self.asked.push(request.clone());
            if what(&request) {
                held.push(Held { request, answer });
            } else {
                let _ = answer.send(Ok(self.reply(&request)));
            }
            cx.run_until_parked();
        }
        held
    }

    /// The service was looked at as often as the watch wants before it believes a change.
    pub fn show(&mut self, cx: &mut VisualTestContext) {
        self.look.asked = Some(json!(self.sent));
        for _ in 0..4 {
            self.updates.send(Update::Look(Box::new(self.look.clone()))).unwrap();
            self.run(cx);
        }
    }

    pub fn stage(&mut self, stages: &[(u8, &str)]) {
        let one = |(n, stage): &(u8, &str)| StageView {
            session_id: id(*n),
            workspace: PathBuf::new(),
            alias: String::new(),
            agent: "agent".into(),
            name: "Agent".into(),
            stage: serde_json::from_value(json!(stage)).unwrap(),
            background: Some(Vec::new()),
        };
        self.look.agents = Some(stages.iter().map(one).collect());
    }

    /// What was typed into a terminal since the last call.
    pub fn typed(&mut self, n: u8) -> String {
        self.hear();
        String::from_utf8(self.typed.remove(&id(n)).unwrap_or_default()).unwrap()
    }

    pub fn sizes_of(&self, n: u8) -> Vec<(u16, u16)> {
        self.sizes.iter().filter(|(of, _)| *of == id(n)).map(|(_, size)| *size).collect()
    }

    /// As the link does it: a view is attached once it told a size, what it sent before that or
    /// after its end is lost, and one that could not be attached has ended.
    fn hear(&mut self) {
        for attach in &mut self.attached {
            while let Ok(message) = attach.from_view.try_recv() {
                let is_there =
                    self.there.iter().any(|screen| Arc::ptr_eq(screen, &attach.screen)) && attach.screen.end().is_none();
                match message {
                    Send::Resize(cols, rows) => {
                        self.sizes.push((attach.id.clone(), (cols, rows)));
                        if is_there {
                            continue;
                        }
                        if self.no_views {
                            *attach.screen.ended.lock().unwrap() = Some(End::CutOff);
                        } else {
                            self.there.push(attach.screen.clone());
                        }
                        // A view in a pane would wait for its next frame here, and the clock of a
                        // test stands still. Only one that nobody sees needs the word.
                        if cols == 0 {
                            let _ = attach.dirty.send(());
                        }
                    }
                    Send::Input(bytes) if is_there => self.typed.entry(attach.id.clone()).or_default().extend(bytes),
                    Send::Input(_) => {}
                }
            }
        }
    }

    pub fn count(&self, what: fn(&Request) -> bool) -> usize {
        self.asked.iter().filter(|r| what(r)).count()
    }

    pub fn layout(&self, path: &str) -> &Layout {
        &self.layouts.iter().find(|(p, _)| p == &PathBuf::from(path)).unwrap().1
    }
}

/// Presses and lets go: a button acts when the key comes up.
pub fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() });
}

/// What is held to open a web address: Ctrl, and Cmd on a Mac.
pub fn opens() -> Modifiers {
    if cfg!(target_os = "macos") { Modifiers::command() } else { Modifiers::control() }
}

/// Clicks a button by its words; `false` if there is none.
pub fn click(cx: &mut VisualTestContext, label: &str) -> bool {
    cx.run_until_parked();
    let selector: &'static str = format!("button {label}").leak();
    let Some(bounds) = cx.debug_bounds(selector) else { return false };
    cx.simulate_click(bounds.center(), Modifiers::default());
    true
}

/// A click by somebody who has seen what is there now.
pub fn click_seen(cx: &mut VisualTestContext, label: &str) -> bool {
    cx.run_until_parked();
    read_it(cx);
    click(cx, label)
}

/// Longer than the time in which the buttons of a new question do nothing.
pub fn read_it(cx: &TestAppContext) {
    cx.executor().advance_clock(std::time::Duration::from_millis(550));
}

/// Made-up folders, written as this system writes them: the name of a project is read from its path.
pub const API: &str = if cfg!(windows) { "C:\\code\\shop-api" } else { "/code/shop-api" };
pub const WEB: &str = if cfg!(windows) { "C:\\code\\shop-web" } else { "/code/shop-web" };

/// Another one beside them.
pub fn folder(name: &str) -> String {
    API.replace("shop-api", name)
}

pub fn tab_with(n: u8) -> Layout {
    Layout::new(Some(SessionId::parse(&id(n)).unwrap()))
}

/// A window on a service with nothing in it yet.
pub fn window(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    window_in(Lang::En, cx)
}

pub fn window_in(lang: Lang, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    window_with(Settings { language: Some(lang), ..Settings::default() }, cx)
}

/// As the app starts with what it wrote down when it was closed.
pub fn window_with(settings: Settings, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let file = std::env::temp_dir().join(format!("weavr-app-test-{}-{:?}.json", std::process::id(), std::thread::current().id()));
    cx.update(|cx| cx.set_global(style_for(&settings, cx.window_appearance())));
    let (link, ends) = Link::pair();
    let (updates, from_service) = unbounded_channel();
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(link, from_service, file.clone(), settings, None, window, cx));
    cx.update(|window, _| window.activate_window());
    let fake = Fake {
        _settings: Leftover(file),
        ends,
        updates,
        layouts: Vec::new(),
        revision: 1,
        ended: Vec::new(),
        refuse: None,
        other_tools: None,
        refuse_ask: false,
        goes_on: false,
        cannot_go_on: Vec::new(),
        tried: Vec::new(),
        going: Some(Vec::new()),
        unreadable: None,
        look: Look { contract: CONTRACT, ..Look::default() },
        asked: Vec::new(),
        members: vec!["elif", "deniz"],
        attached: Vec::new(),
        no_views: false,
        there: Vec::new(),
        sizes: Vec::new(),
        typed: HashMap::new(),
        logins: Vec::new(),
        kept: Some(Vec::new()),
        relay: None,
        shared: json!([]),
        sent: Vec::new(),
        newer: UpdateView::default(),
        works: HashMap::new(),
        count: None,
        question_shown: false,
        refuse_answer: None,
        people: Vec::new(),
        about_member: HashMap::new(),
        refuse_grant: None,
        refuse_removal: None,
        no_computers: false,
        refuse_computers: None,
        history: None,
        refuse_history: None,
        awake: None,
        refuse_awake: None,
        entries: None,
        commands: Vec::new(),
        servers: Vec::new(),
        jobs: Vec::new(),
        artifacts: Default::default(),
        usage: Vec::new(),
        tokens: Default::default(),
        versions: Vec::new(),
        chats: HashMap::new(),
        waits: Vec::new(),
        refuse_view: None,
        tells_read: None,
        refuse_tells_read: None,
    };
    (fake, shell, cx)
}

/// Two projects: api (1) and tests (2) side by side in shop-api, cart (3) in shop-web.
pub fn at_work(cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_in(Lang::En, cx)
}

/// The same, with something else about it before the app looks for the first time.
pub fn at_work_after(cx: &mut TestAppContext, change: impl FnOnce(&mut Fake)) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_as(Lang::En, cx, change)
}

pub fn at_work_as(
    lang: Lang,
    cx: &mut TestAppContext,
    change: impl FnOnce(&mut Fake),
) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_with(Settings { language: Some(lang), ..Settings::default() }, cx, change)
}

/// The same for somebody who chose something before.
pub fn at_work_with(
    settings: Settings,
    cx: &mut TestAppContext,
    change: impl FnOnce(&mut Fake),
) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let settings = Settings { language: settings.language.or(Some(Lang::En)), ..settings };
    let (mut fake, shell, cx) = window_with(settings, cx);
    two_projects(&mut fake);
    change(&mut fake);
    fake.show(cx);
    (fake, shell, cx)
}

pub fn at_work_in(lang: Lang, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    at_work_as(lang, cx, |_| {})
}

pub fn two_projects(fake: &mut Fake) {
    let mut api = tab_with(1);
    let left = api.tabs[0].focus;
    let right = api.split(left, SplitDir::SideBySide).unwrap();
    api.assign(right, SessionId::parse(&id(2)).unwrap());
    api.tabs[0].focus = left;
    fake.project(API, api, 9);
    fake.project(WEB, tab_with(3), 5);
    fake.look.sessions = vec![session(1, "api", API), session(2, "tests", API), session(3, "cart", WEB)];
}

/// Output of the program in a terminal.
pub fn piece(fake: &Fake, n: u8, text: &str) {
    let attach = fake.attached.iter().rev().find(|a| a.id == id(n)).unwrap();
    attach.screen.feed(text.as_bytes());
    attach.dirty.send(()).unwrap();
}

/// The program in a terminal ends, or its view does.
pub fn end(fake: &Fake, n: u8, how: End) {
    let attach = fake.attached.iter().rev().find(|a| a.id == id(n)).unwrap();
    attach.screen.parser().process(b"3 tests failed");
    *attach.screen.ended.lock().unwrap() = Some(how);
    attach.dirty.send(()).unwrap();
}

/// It had ended before: the service sends the last screen, and nothing at all if it has none.
pub fn had_ended(fake: &Fake, n: u8, last_screen: &str, how: End) {
    let attach = fake.attached.iter().rev().find(|a| a.id == id(n)).unwrap();
    attach.screen.redraw(last_screen.as_bytes());
    *attach.screen.ended.lock().unwrap() = Some(how);
    attach.dirty.send(()).unwrap();
}

/// Longer than the time after its end in which Enter does nothing.
pub fn a_while_later(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(weavr_app::ui::terminal::NOT_AGAIN);
}

/// A terminal of Can that Elif can reach for ten minutes.
pub fn shared_out(n: u8, name: &str) -> weavr_client::Held {
    let ends = weavr_types::iso8601_utc(weavr_app::ui::shell::now_ms() + 600_000);
    let share = serde_json::json!({"id": "grt_1", "session_id": id(n), "session_alias": name, "grantee": "elif", "team": "Shop",
        "capabilities": ["discover", "status", "ask"], "mode": "manual", "unlimited": false, "expires_at": ends});
    serde_json::from_value(share).unwrap()
}

type Numbered = Vec<(u32, Vec<u8>)>;

/// A program with nothing in it but resources: a version that says `about`, and one icon.
pub fn program_with_an_icon(about: &str) -> Vec<u8> {
    let sizes = [32u8];
    const ADDRESS: u32 = 0x1000;
    let wide = about.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    for (i, size) in sizes.iter().enumerate() {
        group.extend([*size, *size, 0, 0, 1, 0, 32, 0, 1, 0, 0, 0, i as u8 + 1, 0]);
    }
    let icons = sizes.iter().enumerate().map(|(i, size)| (i as u32 + 1, vec![*size]));
    let kinds: [(u32, Numbered); 3] = [(3, icons.collect()), (14, vec![(1, group)]), (16, vec![(1, wide)])];

    let mut data = Vec::new();
    let directory = |data: &mut Vec<u8>, ids: Vec<u32>| {
        let at = data.len();
        data.extend([0; 12]);
        data.extend((0u16).to_le_bytes());
        data.extend((ids.len() as u16).to_le_bytes());
        for id in &ids {
            data.extend(id.to_le_bytes());
            data.extend([0; 4]);
        }
        at
    };
    let put = |data: &mut Vec<u8>, at: usize, value: u32| data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    let root = directory(&mut data, kinds.iter().map(|(kind, _)| *kind).collect());
    for (k, (_, list)) in kinds.iter().enumerate() {
        let of_kind = directory(&mut data, list.iter().map(|(id, _)| *id).collect());
        put(&mut data, root + 16 + k * 8 + 4, 0x8000_0000 | of_kind as u32);
        for (n, (_, bytes)) in list.iter().enumerate() {
            let languages = directory(&mut data, vec![0x409]);
            put(&mut data, of_kind + 16 + n * 8 + 4, 0x8000_0000 | languages as u32);
            let leaf = data.len();
            put(&mut data, languages + 16 + 4, leaf as u32);
            data.extend((ADDRESS + leaf as u32 + 16).to_le_bytes());
            data.extend((bytes.len() as u32).to_le_bytes());
            data.extend([0; 8]);
            data.extend(bytes);
        }
    }

    let mut file = vec![0; 64];
    file[..2].copy_from_slice(b"MZ");
    file[0x3C] = 64;
    file.extend(b"PE\0\0");
    file.extend([0x64, 0x86, 1, 0]);
    file.extend([0; 12]);
    file.extend([240, 0, 0, 0]);
    let mut optional = vec![0; 240];
    optional[..2].copy_from_slice(&[0x0B, 0x02]);
    optional[112 + 16..112 + 20].copy_from_slice(&ADDRESS.to_le_bytes());
    file.extend(optional);
    let mut section = vec![0; 40];
    section[12..16].copy_from_slice(&ADDRESS.to_le_bytes());
    section[16..20].copy_from_slice(&(data.len() as u32).to_le_bytes());
    section[20..24].copy_from_slice(&512u32.to_le_bytes());
    file.extend(section);
    file.resize(512, 0);
    file.extend(data);
    file
}
