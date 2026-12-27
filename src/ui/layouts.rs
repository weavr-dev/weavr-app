//! The tabs and panes of a project as the service stores them. The terminal interface changes
//! the same ones: a change from there is never written over unseen.
use std::path::{Path, PathBuf};

use gpui::{Context, Window};
use weavr_app_model::panes;
use weavr_client::{Request, Response, SessionView, WentOn};
use weavr_types::{Layout, Panes, workspace_key};

use super::elsewhere::UNSEEN;
use super::shell::Shell;
use super::style::t;

/// What is known of a project's stored layout.
pub struct Stored {
    /// Names it to the service; 0 for an older one, which knows no revisions.
    revision: u64,
    /// The layout of that revision.
    layout: Layout,
    /// One is on its way to the service. The next goes after it: only its reply says what that
    /// one is made from.
    sending: bool,
    next: Option<Layout>,
    /// Another one is there by now, and it was asked for.
    asked: bool,
}

/// A workspace as the service answers with it.
struct Workspace {
    path: PathBuf,
    layout: Layout,
    sessions: Vec<SessionView>,
    revision: u64,
    went_on: Vec<WentOn>,
}

fn workspace(reply: Result<Response, String>) -> Result<Workspace, String> {
    match reply? {
        Response::Workspace { path, layout, sessions, revision, went_on } => {
            Ok(Workspace { path, layout: *layout, sessions, revision, went_on })
        }
        _ => Err("invalid_request".to_owned()),
    }
}

fn open(path: PathBuf, go_on: Option<Vec<String>>) -> Request {
    // A new project begins with the list of what can be started; ended programs stay readable.
    Request::OpenWorkspace { path, cols: 100, rows: 30, empty: true, ended: true, go_on, unseen: false }
}

/// The same for one that nobody looks at. Only for a service that knows it (`elsewhere::UNSEEN`).
pub fn unseen(path: PathBuf, go_on: Option<Vec<String>>) -> Request {
    Request::OpenWorkspace { path, cols: 100, rows: 30, empty: true, ended: true, go_on, unseen: true }
}

impl Shell {
    /// Asks for a project's stored layout, and remembers which one it is. `go_on`: what stopped
    /// with the service is started again first, except these.
    pub fn load_layout(
        &mut self,
        path: PathBuf,
        go_on: Option<Vec<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, Result<(PathBuf, Layout), String>, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        self.try_ask(open(path, go_on), window, cx, |this, reply, window, cx| {
            let found = workspace(reply).map(|w| {
                this.learn(w.sessions);
                this.on_went_on(&w.path, w.went_on, cx);
                let stored = Stored { revision: w.revision, layout: w.layout.clone(), sending: false, next: None, asked: false };
                this.stored.insert(workspace_key(&w.path), stored);
                (w.path, w.layout)
            });
            then(this, found, window, cx);
        });
    }

    /// Asks for the tabs of a project without opening it.
    pub fn look_at_other(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.try_ask(unseen(path, None), window, cx, |this, reply, window, cx| {
            if let Ok(reply) = reply {
                this.learn_other(reply, window, cx);
            }
        });
    }

    /// The answer for a project that is not open. Nothing on the screen changes for it. One that
    /// the service does not know any more has none.
    pub fn learn_other(&mut self, reply: Response, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(found) = workspace(Ok(reply)) else { return };
        let key = workspace_key(&found.path);
        self.learn(found.sessions);
        self.on_went_on(&found.path, found.went_on, cx);
        if self.open.as_ref().is_some_and(|open| open.key == key) {
            // It was opened meanwhile, and may have changed since this answer.
            self.look_at_layout(window, cx);
        } else if !self.stored.get(&key).is_some_and(|stored| stored.sending) {
            // What is on its way was made from the tabs before: it will be refused, and those of
            // then are asked for.
            let stored = Stored { revision: found.revision, layout: found.layout, sending: false, next: None, asked: false };
            self.stored.insert(key, stored);
        }
        self.refresh(window);
    }

    /// Stores the open project's tabs and panes as they are on the screen.
    pub fn save_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mind_move();
        if let Some(open) = &self.open {
            let (path, layout) = (open.path.clone(), open.layout.clone());
            match self.stored.get_mut(&open.key) {
                Some(stored) if stored.sending => stored.next = Some(layout),
                _ => self.send_layout(path, layout, window, cx),
            }
        }
        self.refresh(window);
        cx.notify();
    }

    fn send_layout(&mut self, path: PathBuf, layout: Layout, window: &mut Window, cx: &mut Context<Self>) {
        let key = workspace_key(&path);
        let revision = self.stored.get_mut(&key).map_or(0, |stored| {
            stored.sending = true;
            stored.revision
        });
        let request = Request::SaveLayout {
            path: path.clone(),
            layout: layout.clone(),
            revision: (revision > 0).then_some(revision),
            knows_pins: true,
        };
        self.try_ask(request, window, cx, move |this, reply, window, cx| {
            let stored = this.stored.get_mut(&key);
            let next = stored.and_then(|stored| {
                stored.sending = false;
                if let Ok(Response::LayoutSaved { revision }) = &reply {
                    stored.revision = *revision;
                    stored.layout = layout.clone();
                }
                stored.next.take()
            });
            match reply {
                Err(code) if code == "layout_changed" => this.changed_elsewhere(path, next.unwrap_or(layout), window, cx),
                Err(code) => {
                    this.end_nothing(&key, window);
                    this.say_refusal(&code, cx);
                }
                Ok(_) => match next {
                    Some(next) => this.send_layout(path, next, window, cx),
                    None => this.end_what_waits(&key, window, cx),
                },
            }
        });
    }

    /// `ours` was refused: another one is stored by now. It is shown instead, and said.
    fn changed_elsewhere(&mut self, path: PathBuf, ours: Layout, window: &mut Window, cx: &mut Context<Self>) {
        let key = workspace_key(&path);
        let made_from = self.stored.get_mut(&key).map(|stored| {
            stored.asked = true;
            stored.layout.clone()
        });
        self.load_layout(path, None, window, cx, move |this, found, window, cx| match found {
            // Another number for the same layout, as after an update of the service.
            Ok((path, layout)) if Some(&layout) == made_from.as_ref() => this.send_layout(path, ours, window, cx),
            Ok((path, mut layout)) => {
                // The service has forgotten what ended here: what was started again takes its pane.
                let ended =
                    layout.tabs.iter().flat_map(panes::panes).filter_map(|(pane, id)| Some((pane, this.again.get(id?)?.clone())));
                let ended: Vec<_> = ended.filter(|(_, new)| !layout.has(new)).collect();
                if !ended.is_empty() {
                    ended.into_iter().for_each(|(pane, new)| layout.assign(pane, new));
                    this.send_layout(path.clone(), layout.clone(), window, cx);
                }
                if this.show_layout(&path, layout, window, cx) && !this.is_adrift() {
                    this.say(t(cx, "told.layout_changed"), None, false, cx);
                }
                this.end_what_waits(&key, window, cx);
            }
            Err(code) => {
                if let Some(stored) = this.stored.get_mut(&key) {
                    stored.asked = false;
                }
                this.end_nothing(&key, window);
                this.say_refusal(&code, cx);
            }
        });
    }

    /// Whether the tabs of a project are on their way to the service, or others from there.
    pub fn is_storing(&self, project: &str) -> bool {
        self.stored.get(project).is_some_and(|stored| stored.sending || stored.asked)
    }

    /// Takes over what the terminal interface may have changed meanwhile.
    pub fn look_at_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_at_layout_and(window, cx, |_, _, _| {});
    }

    /// `then` comes only where the layout is now the one of the service.
    pub fn look_at_layout_and(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let Some(open) = &self.open else { return };
        let (key, path) = (open.key.clone(), open.path.clone());
        let busy = |this: &Shell| this.stored.get(&key).is_some_and(|stored| stored.sending);
        if busy(self) {
            return;
        }
        self.try_ask(self::open(path, None), window, cx, move |this, reply, window, cx| {
            let Ok(found) = workspace(reply) else { return };
            let key = workspace_key(&found.path);
            this.learn(found.sessions);
            let Some(stored) = this.stored.get_mut(&key).filter(|stored| !stored.sending) else { return };
            let changed = stored.layout != found.layout;
            (stored.revision, stored.layout) = (found.revision, found.layout.clone());
            // An older service empties the panes of what has ended: its last lines stay here.
            if changed && (found.revision > 0 || !this.shows_ended(cx)) {
                this.show_layout(&found.path, found.layout, window, cx);
            }
            then(this, window, cx);
        });
    }

    /// Puts another layout of the open project on the screen.
    fn show_layout(&mut self, path: &Path, layout: Layout, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = workspace_key(path);
        let mut held = self.held(window, cx);
        // Nobody types into what has ended: whatever goes on for it in its pane has the keyboard.
        let over = held.terminal.as_ref().filter(|id| self.has_ended(id));
        let pane = over.and_then(|id| panes::tab_of(&self.open.as_ref()?.layout, id)).map(|(_, pane)| pane);
        let Some(open) = self.open.as_mut().filter(|o| o.key == key && o.layout != layout) else { return false };
        open.layout = layout;
        if let Some(new) = pane.and_then(|pane| panes::terminal_at(&open.layout, pane)) {
            held.terminal = Some(new);
        }
        self.closings.forget_places();
        self.spare_the_pinned();
        self.mind_move();
        self.alone = None;
        let there = self.keep_pane(&held);
        self.arrange(window, cx);
        self.keep_keyboard(&held, there, window, cx);
        true
    }

    /// The tabs of the projects that are not open, as the service had them last.
    pub fn other_layouts(&self) -> impl Iterator<Item = (&String, &Layout)> {
        let open = self.open.as_ref().map(|open| &open.key);
        self.stored.iter().filter(move |(key, _)| Some(*key) != open).map(|(key, stored)| (key, &stored.layout))
    }

    /// The tabs of a project as far as they are known: on the screen, or as the service had them.
    pub fn layout_of(&self, project: &str) -> Option<&Layout> {
        let open = self.open.as_ref().filter(|open| open.key == project).map(|open| &open.layout);
        open.or_else(|| self.stored.get(project).map(|stored| &stored.layout))
    }

    /// Asks what is known of the terminals in the open project, also of those that ended.
    pub fn learn_ended(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let Some(path) = self.open.as_ref().map(|open| open.path.clone()) else { return };
        self.try_ask(self::open(path, None), window, cx, |this, reply, window, cx| match workspace(reply) {
            Ok(found) => {
                this.learn(found.sessions);
                then(this, window, cx);
            }
            Err(code) => this.say_refusal(&code, cx),
        });
    }

    /// The same for a project that is not open.
    pub fn learn_ended_in(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let ask = if self.look.contract >= UNSEEN { unseen(path, None) } else { self::open(path, None) };
        self.try_ask(ask, window, cx, |this, reply, window, cx| match reply {
            Ok(reply) => {
                this.learn_other(reply, window, cx);
                then(this, window, cx);
            }
            Err(code) => this.say_refusal(&code, cx),
        });
    }

    /// Its pane goes from the tabs of a project that is not open.
    pub fn take_from_others(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let has = |(key, layout): (&String, &Layout)| Some((key.clone(), panes::tab_of(layout, id)?.1, layout.clone()));
        let found = self.other_layouts().find_map(has);
        if let Some((project, pane, mut layout)) = found.filter(|(_, pane, layout)| !layout.keeps(Panes::One(*pane))) {
            layout.close(pane);
            self.store_other(&project, layout, window, cx);
        }
    }

    /// Stores the tabs of a project that is not open.
    pub fn store_other(&mut self, project: &str, layout: Layout, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(project) = self.projects().into_iter().find(|one| one.key == project) {
            self.send_layout(project.folder, layout, window, cx);
        }
    }

    fn shows_ended(&self, cx: &Context<Self>) -> bool {
        self.views.values().any(|(view, _)| view.read(cx).end().is_some())
    }

    /// Keeps what sessions are called and what was started in them, also after they ended.
    pub fn learn(&mut self, sessions: Vec<SessionView>) {
        for mut session in sessions {
            // Only a project's own list and the end of a terminal say these two.
            if let Some(before) = self.known.get(&session.id) {
                session.continues = session.continues.or(before.continues);
                session.left |= before.left;
            }
            self.known.insert(session.id.clone(), session);
        }
    }
}
