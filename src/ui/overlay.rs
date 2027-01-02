//! What lies over the terminals: one thing at a time. Esc closes it and gives the keyboard
//! back to the terminal. Opening something here never ends, shares or sends anything.
use std::cell::Cell;
use std::path::{Path, PathBuf};

use gpui::{Context, Div, Entity, KeyDownEvent, Pixels, Point, SharedString, Window, div, point, prelude::*, px};
use weavr_app_model::asked;
use weavr_app_model::keymap::{Chord, Command, MacCommand, Side, command_for};
use weavr_app_model::launch::Choice;
use weavr_app_model::marks::Kind;
use weavr_app_model::names::why_no_name;
use weavr_app_model::panes::{self, names_after_tab, shown_name};
use weavr_app_model::parts;
use weavr_app_model::pinned;
use weavr_app_model::share::Form;
use weavr_app_model::talk::Person;
use weavr_app_model::team::Theirs;
use weavr_app_model::text::printable;
use weavr_app_model::tree::{Ended, Row, Terminal};
use weavr_app_model::unsent::Begun;
use weavr_client::{PairCode, Request, Response};
use weavr_types::{Panes, Tab};

use super::closing::{Leaving, Spot};
use super::field::{Field, FieldEvent};
use super::going_on::GOES_ON;
use super::keys::with_cmd;
use super::palette::Palette;
use super::part_menu::Deed;
use super::peek::Peeked;
use super::sealed_view::{Back, CodeWindow, code_refusal};
use super::shell::{Place, Shell, TITLE_HEIGHT, folder_name};
use super::stops::{Stops, page};
use super::style::{c, t, tf, theme, u};
use super::team_view::Invite;
use super::work_view::Looked;
use crate::folders;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Look,
    Terminals,
    /// How each agent is started (`adapter-20`).
    Agents,
    Usage,
    Artifacts,
    Jobs,
    Servers,
    Mods,
    Alerts,
    Keyboard,
    Team,
    Remote,
    Updates,
    Experimental,
    About,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MenuItem {
    Run(Command),
    /// For this terminal, whichever has the keyboard.
    For(Command, String),
    ForTab(Command, Spot),
    RenameProject(PathBuf),
    ShareProject(PathBuf),
    MoveProject(PathBuf, Side),
    ForgetProject(PathBuf),
    /// A web address in a terminal.
    Open(String),
    /// The list of the last prompts to the agent in a terminal, opened here.
    Prompts(String, Point<Pixels>),
    /// One of them, by its row and its beginning.
    Prompt(String, usize, SharedString),
    /// This row of a terminal is pinned beside it, or its pin is taken away.
    PinLine(String, usize),
    /// The list of the pinned lines in a terminal, opened here.
    Places(String, Point<Pixels>),
    /// One of them, by its kind, its row and its beginning.
    Place(String, Kind, usize, SharedString),
    /// A terminal or a chat: the switch for the agent in this one.
    View(String),
    /// An agent that ended and takes up its conversation.
    /// One that ended: with its conversation, or anew.
    StartOver(String, bool),
    Continue(String),
    /// The shares of this very terminal, as they stood when the menu was opened. `named`: the menu is
    /// about more than this terminal.
    EndSharing {
        terminal: String,
        grants: Vec<String>,
        named: bool,
    },
    /// What is done with the list or the panel of a mod as a whole.
    OfPart(Peeked, Deed),
    /// What a mod offers for a part of its panel. `over`: the panel is a window over the terminals.
    OfMod {
        id: String,
        run: u64,
        row: parts::Row,
        over: bool,
    },
}

impl MenuItem {
    /// Rows that belong together stand together, in the same order in every menu; what takes
    /// something away is last.
    pub fn group(&self) -> u8 {
        let command = match self {
            MenuItem::Run(command) | MenuItem::For(command, _) | MenuItem::ForTab(command, _) => *command,
            MenuItem::Open(_)
            | MenuItem::View(_)
            | MenuItem::StartOver(..)
            | MenuItem::Continue(_)
            | MenuItem::Prompt(..)
            | MenuItem::Place(..)
            | MenuItem::OfMod { .. } => return 0,
            MenuItem::Prompts(..) | MenuItem::PinLine(..) | MenuItem::Places(..) => return 1,
            MenuItem::RenameProject(_) | MenuItem::ShareProject(_) | MenuItem::EndSharing { .. } => return 2,
            MenuItem::MoveProject(..) => return 4,
            MenuItem::ForgetProject(_) => return 5,
            MenuItem::OfPart(_, Deed::Put(_) | Deed::PutOver) => return 0,
            MenuItem::OfPart(..) => return 5,
        };
        match command {
            Command::Paste | Command::Find => 1,
            Command::SplitRight | Command::SplitBelow | Command::Alone => 3,
            Command::CarryPane
            | Command::CarryTab
            | Command::OwnTab
            | Command::MovePane(_)
            | Command::MoveTab(_)
            | Command::PinTab => 4,
            Command::ToBackground | Command::ClosePane | Command::CloseTab | Command::CloseEndedTabs | Command::EndProgram => 5,
            Command::UsualPlaces => 6,
            _ => 2,
        }
    }
}

/// What a dialog with one field is for.
#[derive(Debug, Clone, PartialEq)]
pub enum About {
    RenameTerminal(String),
    Describe(String),
    RenameTab(Spot),
    RenameProject(PathBuf),
    /// A paired browser or phone, by its id.
    RenameDevice(String),
    Project,
    CreateTeam,
    JoinTeam,
    Invite,
    Server,
    /// A question to the agent in a teammate's terminal.
    Ask(Theirs),
    /// The code that another computer shows: that of a teammate, or this one (its id and name) of the
    /// person's own.
    Code {
        with: Option<Person>,
        own: Option<(String, String)>,
        back: Back,
    },
}

impl About {
    /// Dialogs of the Team page. A question can be asked from elsewhere too.
    fn of_team(&self) -> bool {
        matches!(self, About::CreateTeam | About::JoinTeam | About::Invite | About::Server | About::Ask(_))
    }
}

pub struct Dialog {
    pub about: About,
    pub title: SharedString,
    pub field: Entity<Field>,
    /// What was in the field when it opened.
    begun: String,
    pub wrong: Option<SharedString>,
    /// It was sent and nothing came back yet: Enter again must not do it twice.
    pub sent: bool,
    /// Folders that fit what is typed, and the chosen one.
    pub found: Vec<PathBuf>,
    pub at: Option<usize>,
    /// It was opened from the settings and goes back there.
    from_settings: bool,
    /// No window: the field is where the name is that it changes.
    in_place: bool,
}

impl Dialog {
    fn goes_to_team(&self) -> bool {
        self.about.of_team() && (self.from_settings || !matches!(self.about, About::Ask(_)))
    }
}

/// What was sent from a dialog. Its reply may come when that one is closed and another is open.
#[derive(Default)]
struct Sent {
    window: u64,
    title: SharedString,
    of_team: bool,
}

pub struct NewTerminal {
    pub place: Place,
    pub choices: Vec<Choice>,
    pub at: usize,
    /// A key moved it: it is brought into sight once.
    pub moved: Cell<bool>,
    /// The pane beside which it goes, if not in a tab of its own.
    pub beside: Option<Spot>,
}

pub struct QuestionsPanel {
    pub chosen: Option<String>,
}

pub enum Overlay {
    Palette(Palette),
    New(NewTerminal),
    Menu {
        /// What it is for, if that is not plain from where it opens.
        title: SharedString,
        items: Vec<MenuItem>,
        at: Point<Pixels>,
        chosen: usize,
    },
    Dialog(Dialog),
    End {
        id: String,
        name: String,
    },
    Questions(QuestionsPanel),
    /// The people of the team and what they write: that this lies over the terminals. What is open in
    /// it is in `Talks`.
    Team,
    Share(Form),
    /// The code of a terminal that was just shared live.
    LiveCode,
    /// A tab or pane in which something goes on, or could go on.
    Close(Box<Leaving>),
    /// What goes on before Weavr starts again.
    Restart(Vec<SharedString>),
    /// Lines for a program that would run each of them at once.
    Paste(super::pasting::Lines),
    /// A key that was pasted for an agent or for people.
    Keys(super::clips::Keys),
    /// Pictures that an agent got.
    Pictures(Vec<PathBuf>),
    /// A project to be taken off the list.
    Forget {
        path: PathBuf,
        name: String,
    },
    /// What becoming a chat would end: words that were typed and not sent (`drops`), or a share.
    ToChat {
        id: String,
        drops: bool,
    },
    LogOut,
    /// What a switch to this account would end now.
    EndLive(weavr_client::AccountView, Vec<SharedString>),
    RemoveAccount(weavr_client::AccountView),
    /// Two computers are compared by a code.
    Code(CodeWindow),
    /// The instructions of a command, before the team gets them.
    Give(Box<super::offers::Giving>),
    /// A teammate's instructions, to be read before they are turned on.
    Offer(Box<super::offer_view::Reading>),
    /// Another computer of one's own is to leave the account.
    TakeOut {
        device: String,
        name: String,
        back: Back,
    },
    /// A title and lines with nothing to decide.
    Read(SharedString, Vec<SharedString>),
    Settings(Page),
    /// What this mod may do, before it is turned on.
    Permit(String),
    RemoveMod(String),
    /// Before a copy that somebody may have changed is replaced.
    Replace(Box<super::mods::Replacing>),
    /// The panel of a mod that has no place beside the terminals.
    Mod(String),
    /// What a piece of background work does.
    Work(Looked),
}

impl Shell {
    /// What hides the terminals or a part of them; a name that is changed in its place does not.
    pub fn over_the_terminals(&self) -> Option<&Overlay> {
        self.overlay.as_ref().filter(|overlay| !matches!(overlay, Overlay::Dialog(dialog) if dialog.in_place))
    }

    /// Puts `overlay` over the terminals, with the keyboard on its first part.
    pub fn open_overlay(&mut self, overlay: Overlay, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = Some(overlay);
        self.mods.choosing = None;
        self.opened += 1;
        cx.global::<Stops>().to_top();
        window.focus(&self.panel.clone(), cx);
        cx.notify();
    }

    pub fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = None;
        self.focus_terminal(window, cx);
    }

    /// Esc and Cancel: back to where it was opened from.
    pub fn leave_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let of_a_computer = match &self.overlay {
            Some(Overlay::Code(CodeWindow { back, .. }) | Overlay::TakeOut { back, .. }) => Some(*back),
            Some(Overlay::Dialog(Dialog { about: About::Code { back, .. }, .. })) => Some(*back),
            _ => None,
        };
        if let Some(back) = of_a_computer {
            return self.go_back(back, window, cx);
        }
        if matches!(&self.overlay, Some(Overlay::Dialog(Dialog { about: About::RenameDevice(_), .. }))) {
            return self.open_settings_page(Page::Remote, window, cx);
        }
        if matches!(self.overlay, Some(Overlay::Give(_) | Overlay::Offer(_))) {
            // What was open among the messages still is.
            return self.show_messages(window, cx);
        }
        let of_team = match &self.overlay {
            Some(Overlay::Dialog(dialog)) => dialog.goes_to_team(),
            Some(Overlay::LogOut | Overlay::EndLive(..) | Overlay::RemoveAccount(_)) => true,
            _ => false,
        };
        if of_team {
            self.open_settings_page(Page::Team, window, cx);
        } else if matches!(self.overlay, Some(Overlay::LiveCode)) {
            self.leave_code(window, cx);
        } else if matches!(self.overlay, Some(Overlay::Restart(_))) {
            self.open_settings_page(Page::Updates, window, cx);
        } else if matches!(self.overlay, Some(Overlay::Permit(_) | Overlay::RemoveMod(_) | Overlay::Replace(_))) {
            self.open_mods_page(window, cx);
        } else if let Some(id) = self.mod_below_menu().map(str::to_owned) {
            self.open_overlay(Overlay::Mod(id), window, cx);
        } else if self.lies_below_menu(window) {
            // Their menu is left, they are not.
            self.show_messages(window, cx);
            self.go_to_field(window, cx);
        } else {
            self.close_overlay(window, cx);
        }
    }

    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| Field::new(t(cx, "cmd.commands"), t(cx, "palette.hint"), "", false, cx));
        cx.subscribe(&field, |this, _, _: &FieldEvent, cx| {
            if let Some(Overlay::Palette(p)) = &mut this.overlay {
                p.at = 0;
                p.marked.take();
                p.scroll.scroll_to_item(0);
            }
            cx.notify();
        })
        .detach();
        let focus = field.read(cx).focus.clone();
        let tab = self.open.as_ref().and_then(|open| self.spot_of_tab(open.layout.active_tab));
        self.opened += 1;
        self.overlay = Some(Overlay::Palette(Palette::new(field, self.current(), tab)));
        window.focus(&focus, cx);
        cx.notify();
    }

    pub fn open_new_terminal(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let choices = self.startable();
        let first = self.agents.told.as_ref().and_then(|kept| kept.first.as_ref());
        let first = first.or(self.settings.last_start.as_ref());
        let at = choices.iter().position(|c| Some(&c.id) == first).unwrap_or(0);
        let beside = self.spot_of_focus();
        self.open_overlay(Overlay::New(NewTerminal { place, choices, at, moved: Cell::new(true), beside }), window, cx);
        self.look_for_others(cx);
    }

    pub fn open_menu(&mut self, items: Vec<MenuItem>, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_overlay(Overlay::Menu { title: SharedString::default(), items, at, chosen: 0 }, window, cx);
    }

    pub fn project_menu(&self, folder: &Path) -> Vec<MenuItem> {
        let key = weavr_types::workspace_key(folder);
        let moves = [Side::Up, Side::Down].into_iter().filter(|side| self.beside_project(&key, *side).is_some());
        let mut items = vec![MenuItem::RenameProject(folder.to_owned()), MenuItem::ShareProject(folder.to_owned())];
        items.extend(moves.map(|side| MenuItem::MoveProject(folder.to_owned(), side)));
        items.push(MenuItem::ForgetProject(folder.to_owned()));
        items
    }

    /// `in_pane`: opened over the terminal itself, where one pastes and looks for words. In the
    /// list of terminals neither is meant, and the first row must do no harm.
    pub fn open_terminal_menu(
        &mut self,
        id: &str,
        in_pane: bool,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut commands = if in_pane && !self.is_chat(id) { vec![Command::Paste, Command::Find] } else { Vec::new() };
        // A terminal of another project, or without a tab, has no pane to do these in.
        let has_pane = self.spot_of(id).is_some();
        if !has_pane {
            commands = vec![Command::RenameTerminal, Command::Describe, Command::Share, Command::Pin, Command::EndProgram];
            if self.terminal(id).is_none() {
                // It ended in another workspace: it is started again where its pane is.
                commands = vec![Command::Pin];
            }
        } else if self.terminal(id).is_some() {
            commands.extend([
                Command::RenameTerminal,
                Command::Describe,
                Command::Share,
                Command::Pin,
                Command::SplitRight,
                Command::SplitBelow,
                Command::Alone,
                Command::ToBackground,
                // It asks first where something would be lost.
                Command::ClosePane,
            ]);
            // There closing ends nothing.
            commands.extend((self.look.contract < GOES_ON).then_some(Command::EndProgram));
        } else {
            commands.retain(|command| *command == Command::Find);
            commands.extend([Command::Pin, Command::ClosePane]);
            commands.extend(Some(Command::CloseEndedTabs).filter(|c| self.possible(*c)));
        }
        commands.extend(self.pane_moves(id));
        let links = self.views.get(id).map(|(view, _)| view.read(cx).links_for(at)).unwrap_or_default();
        let ways = self.ways_on(id).into_iter().filter(|_| has_pane);
        let ways = ways.map(|(_, how)| MenuItem::StartOver(id.to_owned(), how));
        let about = commands.into_iter().map(|command| MenuItem::For(command, id.to_owned()));
        let mut items: Vec<_> = ways.chain(links.into_iter().map(MenuItem::Open)).chain(about).collect();
        if let Some(share) = items.iter().position(|item| matches!(item, MenuItem::For(Command::Share, _))) {
            items.splice(share + 1..share + 1, self.sharing_rows(&[id.to_owned()]));
        }
        let sent = in_pane && self.views.get(id).is_some_and(|(view, _)| !view.read(cx).prompts().is_empty());
        items.extend(sent.then(|| MenuItem::Prompts(id.to_owned(), at)));
        if let Some(view) = self.views.get(id).filter(|_| in_pane).map(|(view, _)| view.read(cx)) {
            items.extend(view.line_to_pin(Some(at)).map(|row| MenuItem::PinLine(id.to_owned(), row)));
            items.extend(view.has_places().then(|| MenuItem::Places(id.to_owned(), at)));
        }
        // Alone in its tab it is the tab.
        let spot = self.spot_of(id).filter(|spot| spot.pane().and_then(|pane| self.turns_pin(Panes::One(pane))).is_some());
        items.extend(spot.map(|spot| MenuItem::ForTab(Command::PinTab, spot)));
        items.sort_by_key(MenuItem::group);
        if self.offers_view(id) {
            items.insert(0, MenuItem::View(id.to_owned()));
        }
        let title = self.full_name(id).unwrap_or_default().into();
        self.open_overlay(Overlay::Menu { title, items, at, chosen: 0 }, window, cx);
    }

    fn open_dialog(
        &mut self,
        about: About,
        title: SharedString,
        (label, hint): (&str, &str),
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mono = matches!(about, About::Project | About::Code { .. });
        let field = cx.new(|cx| Field::new(t(cx, label), t(cx, hint), text, mono, cx));
        self.hear_field(&field, window, cx);
        let focus = field.read(cx).focus.clone();
        let from_settings = matches!(self.overlay, Some(Overlay::Settings(_)));
        let (wrong, sent, found, at) = (None, false, Vec::new(), None);
        self.opened += 1;
        self.overlay = Some(Overlay::Dialog(Dialog {
            about,
            title,
            field,
            begun: text.to_owned(),
            wrong,
            sent,
            found,
            at,
            from_settings,
            in_place: false,
        }));
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Nothing was opened yet: the main area asks for a folder.
    pub fn open_first_run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start = folders::start_of(None);
        let field = cx.new(|cx| Field::new(t(cx, "project.label"), t(cx, "project.hint"), &start, true, cx));
        self.hear_field(&field, window, cx);
        let focus = field.read(cx).focus.clone();
        self.first = Some(Dialog {
            about: About::Project,
            begun: start.clone(),
            title: SharedString::default(),
            field,
            wrong: None,
            sent: false,
            found: Vec::new(),
            at: None,
            from_settings: false,
            in_place: false,
        });
        if self.overlay.is_none() && !self.is_adrift() {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// Opens a folder that was found for what is typed.
    pub fn open_found(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = None;
        self.first = None;
        self.open_project(path, window, cx);
    }

    /// Looks for folders while a path is typed, away from the interface: a disk can be slow.
    pub fn hear_field(&mut self, field: &Entity<Field>, window: &mut Window, cx: &mut Context<Self>) {
        cx.subscribe_in(field, window, |this, field, _: &FieldEvent, window, cx| {
            let room = if this.first.is_some() { Self::first_page(window).folders } else { usize::MAX };
            let typed = field.read(cx).text().to_owned();
            let Some(dialog) = this.dialog_mut() else { return };
            dialog.wrong = None;
            dialog.at = None;
            if dialog.about != About::Project {
                return;
            }
            let looked_for = typed.clone();
            let found = cx.background_executor().spawn(async move { folders::complete(&looked_for) });
            cx.spawn_in(window, async move |this, cx| {
                let found = found.await;
                let _ = this.update(cx, |this: &mut Shell, cx| {
                    if let Some(dialog) = this.dialog_mut().filter(|d| d.field.read(cx).text() == typed) {
                        dialog.found = found;
                        dialog.found.truncate(room);
                    }
                    cx.notify();
                });
            })
            .detach();
        })
        .detach();
    }

    /// The dialog that is open, or the folder field of the first run.
    pub fn dialog_mut(&mut self) -> Option<&mut Dialog> {
        match &mut self.overlay {
            Some(Overlay::Dialog(dialog)) => Some(dialog),
            Some(_) => None,
            None => self.first.as_mut(),
        }
    }

    pub fn open_rename(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.terminal_name(id).unwrap_or_default();
        let title = tf(cx, "rename.terminal", &[("name", &name)]);
        self.open_dialog(About::RenameTerminal(id.to_owned()), title, ("rename.label", "rename.hint"), &name, window, cx);
    }

    pub fn open_rename_device(&mut self, id: &str, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let title = tf(cx, "remote.name", &[("name", name)]);
        self.open_dialog(About::RenameDevice(id.to_owned()), title, ("rename.label", "remote.name_hint"), name, window, cx);
    }

    pub fn open_describe(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(terminal) = self.terminal(id).cloned() else { return };
        let title = tf(cx, "describe.title", &[("name", &terminal.full_name())]);
        let text = terminal.about.unwrap_or_default();
        self.open_dialog(About::Describe(terminal.id), title, ("describe.label", "describe.hint"), &text, window, cx);
    }

    pub fn open_rename_tab(&mut self, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tab_at(&spot).and_then(|index| self.open.as_ref()?.layout.tabs.get(index));
        let Some(tab) = tab else { return };
        let name = tab.title.clone().unwrap_or_default();
        let title = t(cx, "rename.tab");
        self.open_dialog(About::RenameTab(spot), title, ("rename.label", "rename.back_to_own"), &name, window, cx);
    }

    fn open_rename_project(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.project_called(&path);
        let title = tf(cx, "rename.project", &[("name", &name)]);
        self.open_dialog(About::RenameProject(path), title, ("rename.label", "rename.back_to_own"), &name, window, cx);
    }

    pub fn rename_tab_here(&mut self, spot: Spot, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.tab_at(&spot).and_then(|index| self.open.as_ref()?.layout.tabs.get(index));
        let Some(tab) = tab.cloned() else { return };
        // A name has no room in one that is small.
        if tab.pinned {
            return self.open_rename_tab(spot, window, cx);
        }
        let called = |tab: &Tab| shown_name(tab, |id| self.shown_name(id));
        let (name, own) = (called(&tab), called(&Tab { title: None, ..tab.clone() }));
        self.open_rename_tab(spot, window, cx);
        self.put_in_place(name, own, cx);
    }

    pub fn rename_project_here(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (name, own) = (self.project_called(&path), folder_name(&path));
        self.open_rename_project(path, window, cx);
        self.put_in_place(name, own, cx);
    }

    /// The window for a name that was just opened becomes a field in the place of that name, all of
    /// it selected. While it is empty it shows the name of its own that it would get.
    fn put_in_place(&mut self, name: String, own: String, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog_mut() else { return };
        dialog.in_place = true;
        dialog.field.clone().update(cx, |field, cx| {
            field.hint = own.into();
            field.set(&name, cx);
            field.select_all(cx);
        });
        dialog.begun = name;
    }

    /// The field in the place of a name, if the one that `is` meant is being changed there.
    pub fn draw_in_place(&self, is: impl Fn(&About) -> bool, cx: &mut Context<Self>) -> Option<Div> {
        let Some(Overlay::Dialog(dialog)) = &self.overlay else { return None };
        if !dialog.in_place || !is(&dialog.about) {
            return None;
        }
        let t_ = theme(cx);
        let place = div().debug_selector(|| "rename here".into()).flex_1().min_w_0().px(u(3.)).flex().items_center();
        let place = place.bg(c(t_.screen)).border_1().border_color(c(t_.accent)).rounded(u(3.)).child(dialog.field.clone());
        // Around the field too: a press there is not one on the tab.
        let place = place.on_any_mouse_down(|_, _, cx| cx.stop_propagation());
        Some(place.on_mouse_down_out(cx.listener(|this, _, window, cx| this.finish_dialog(window, cx))))
    }

    pub fn open_project_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start = folders::start_of(self.open.as_ref().map(|o| o.path.as_path()));
        self.open_dialog(About::Project, t(cx, "project.title"), ("project.label", "project.hint"), &start, window, cx);
    }

    pub fn open_end(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(terminal) = self.terminal(id) else { return };
        let (id, name) = (terminal.id.clone(), terminal.full_name());
        self.open_overlay(Overlay::End { id, name }, window, cx);
    }

    pub fn open_create_team(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_dialog(About::CreateTeam, t(cx, "team.create"), ("team.create_label", ""), "", window, cx);
    }

    pub fn open_join_team(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_dialog(About::JoinTeam, t(cx, "team.join"), ("team.join_label", ""), "", window, cx);
    }

    pub fn open_invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_dialog(About::Invite, t(cx, "team.invite"), ("team.invite_label", ""), "", window, cx);
    }

    pub fn open_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let server = self.desk.server();
        self.open_dialog(
            About::Server,
            t(cx, "team.other_server"),
            ("team.server_label", "team.server_hint"),
            &server,
            window,
            cx,
        );
    }

    /// For the code that a teammate reads out, or that another computer of one's own shows.
    pub fn open_type_code(
        &mut self,
        with: Option<Person>,
        own: Option<(String, String)>,
        back: Back,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = match (&with, &own) {
            (Some(with), _) => tf(cx, "sealed.type_title", &[("who", &with.login)]),
            (None, own) => {
                let name = own.as_ref().map(|(_, name)| name.as_str()).unwrap_or_default();
                tf(cx, "sealed.type_own_title", &[("computer", name)])
            }
        };
        self.open_dialog(About::Code { with, own, back }, title, ("sealed.code_label", "sealed.code_hint"), "", window, cx);
    }

    pub fn open_ask(&mut self, share: Theirs, window: &mut Window, cx: &mut Context<Self>) {
        let title = if share.has_no_agent() { "asked.owner_title" } else { "asked.ask_title" };
        let title = tf(cx, title, &[("who", &share.owner), ("terminal", &self.name_of_theirs(&share))]);
        let begun = self.begun(&share.owner, &share.id).unwrap_or_default().to_owned();
        self.open_dialog(About::Ask(share), title, ("asked.label", "asked.label"), &begun, window, cx);
        if let Some(field) = self.dialog_mut().map(|dialog| dialog.field.clone()) {
            self.hear_unsent(&field, cx);
        }
    }

    pub fn open_questions(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let needs = || self.questions.iter().find(|q| q.needs_owner()).map(|q| q.id.clone());
        let answer = || self.asked.iter().find(|a| self.unread.contains(&a.id)).map(|a| a.id.clone());
        let chosen = id
            .or_else(needs)
            .or_else(answer)
            .or_else(|| self.questions.last().map(|q| q.id.clone()).or(self.asked.first().map(|a| a.id.clone())));
        // A field that was opened and left empty does not stand in the way of a yes.
        self.written.retain(|_, field| !field.read(cx).text().trim().is_empty());
        self.open_overlay(Overlay::Questions(QuestionsPanel { chosen }), window, cx);
        self.read_answer(window, cx);
    }

    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings_page(Page::Look, window, cx);
    }

    pub fn open_settings_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.open_overlay(Overlay::Settings(page), window, cx);
        self.load_page(page, window, cx);
    }

    /// Asks for what a page shows and nothing else needs.
    pub fn load_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        match page {
            Page::Team => {
                self.load_accounts(window, cx);
                self.load_team(window, cx);
                self.load_tells_read(window, cx);
            }
            Page::Updates => self.load_updates(window, cx),
            Page::Mods => {
                self.load_mods(cx);
                self.look_if_due(cx);
            }
            Page::Terminals => {
                self.look_at_sign_in(cx);
                self.load_history(window, cx);
            }
            Page::Agents => self.load_agents(window, cx),
            Page::Usage => self.load_usage(window, cx),
            Page::Artifacts => self.load_artifacts(window, cx),
            Page::Jobs => self.load_jobs(window, cx),
            Page::Servers => self.load_servers(window, cx),
            Page::Remote => self.forget_phone_question(),
            _ => {}
        }
    }

    // ---- keys ----

    /// Every key press, before the terminal gets it.
    pub fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.touch();
        self.note_use(window);
        if ev.keystroke.key == "escape" && self.drop_it(window, cx) {
            return cx.stop_propagation();
        }
        if self.copy_changes(ev, window, cx) {
            return cx.stop_propagation();
        }
        if self.copy_picked(ev, window, cx) {
            return cx.stop_propagation();
        }
        if self.enter_from_elsewhere(ev, window, cx) {
            return cx.stop_propagation();
        }
        if self.carry_key(ev, window, cx) {
            return cx.stop_propagation();
        }
        // AltGr makes a character: that is text, never a command.
        if ev.prefer_character_input {
            return;
        }
        let m = ev.keystroke.modifiers;
        let plain = !m.control && !m.alt && !m.platform;
        let chord = Chord { key: &ev.keystroke.key, ctrl: m.control, shift: m.shift, alt: m.alt };
        let command = command_for(&chord, self.settings.f1);
        if plain && command.is_none() && self.has_visits_open() {
            if self.visits_key(ev, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if plain && command.is_none() && self.mods.choosing.is_some() {
            if self.choosing_key(ev, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        if plain && ev.keystroke.key == "enter" && !ev.is_held && self.enter_in_mod(window, cx) {
            return cx.stop_propagation();
        }
        let with_it = self.views.values().find(|(v, _)| v.read(cx).focus.is_focused(window)).filter(|_| self.overlay.is_none());
        let terminal_has_it = with_it.is_some();
        let has_ended = with_it.is_some_and(|(v, _)| v.read(cx).end().is_some());
        if self.overlay.is_none() && self.menu_by_key(ev, terminal_has_it, window, cx) {
            cx.stop_propagation();
            return;
        }
        let taken = if self.overlay.is_some() {
            plain && self.overlay_key(ev, window, cx)
        } else if self.in_changes(window) {
            plain && self.changes_key(&ev.keystroke.key, window, cx)
        } else if self.finding(window, cx) {
            plain && self.find_key(&ev.keystroke.key, m.shift, window, cx)
        } else if self.in_chat(window, cx) {
            plain && self.chat_key(ev, window, cx)
        } else if self.tree_focus.is_focused(window) {
            // With Alt a row is moved.
            (plain || m.alt && !m.control && !m.platform) && self.tree_key(ev, window, cx)
        } else if self.in_messages(window, cx) {
            plain && self.messages_key(ev, window, cx)
        } else if !terminal_has_it {
            plain && !self.goes_nowhere(window, cx) && self.empty_key(ev, window, cx)
        } else if plain && ev.keystroke.key == "escape" && self.changes.is_some() {
            // The list can be open while the terminal still holds the keyboard; Esc closes it there too.
            self.close_changes(window, cx);
            true
        } else {
            false
        };
        if taken {
            cx.stop_propagation();
            return;
        }
        // Below a program that ended are buttons, and nothing takes Tab any more.
        if (!terminal_has_it || has_ended) && plain && ev.keystroke.key == "tab" {
            self.move_on(m.shift, window, cx);
            self.empty_moved.set(true);
            cx.stop_propagation();
            return;
        }
        // From a button back to the terminal.
        if !terminal_has_it && self.overlay.is_none() && self.open.is_some() && plain && ev.keystroke.key == "escape" {
            self.focus_terminal(window, cx);
            cx.stop_propagation();
            return;
        }
        if let Some(MacCommand::Run(command)) = with_cmd(ev) {
            cx.stop_propagation();
            return self.run_with_cmd(command, ev.is_held, window, cx);
        }
        let Some(command) = command else { return };
        // While something is typed into a field these belong to it.
        let in_field =
            self.overlay.is_some() || self.in_a_mod_field(window, cx) || self.in_messages(window, cx) || self.in_chat(window, cx);
        if in_field && matches!(command, Command::Copy | Command::Paste) {
            return;
        }
        cx.stop_propagation();
        self.run_by_key(command, window, cx);
    }

    /// The menus of the right mouse button. Shift+F10 belongs to the program in a terminal. A part of
    /// a mod's panel hears these keys itself.
    fn menu_by_key(&mut self, ev: &KeyDownEvent, in_terminal: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let in_tree = self.tree_focus.is_focused(window);
        let key = ev.keystroke.key.as_str();
        if !(key == "menu" || key == "f10" && ev.keystroke.modifiers.shift && in_tree) {
            return false;
        }
        let rows = if in_tree { self.tree_rows() } else { Vec::new() };
        let list = self.column_room(window);
        let in_list = point(px(40.), px(TITLE_HEIGHT * 2.)) + point(px(list.x), px(list.y)) * Self::scale(window);
        if let Some(Row::Project { project, .. }) = rows.get(self.tree_place(&rows)) {
            self.open_menu(self.project_menu(&project.folder), in_list, window, cx);
        } else if let Some(Row::Terminal(Terminal { id, .. }) | Row::Ended(Ended { id, .. })) = rows.get(self.tree_place(&rows)) {
            self.open_terminal_menu(id, false, in_list, window, cx);
        } else if in_terminal && let Some(id) = self.current() {
            let at = self.views.get(&id).map(|(view, _)| view.read(cx).place().0).unwrap_or_default();
            self.open_terminal_menu(&id, true, at, window, cx);
        }
        in_tree || in_terminal
    }

    /// Tab. What lies behind an open window is passed over: nobody sees it.
    pub fn move_on(&self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let from = window.focused(cx);
        let mut first = None;
        loop {
            if back {
                window.focus_prev(cx)
            } else {
                window.focus_next(cx)
            }
            let now = window.focused(cx);
            let within = self.within_visits().or(self.overlay.as_ref().map(|_| &self.over));
            if within.is_none_or(|within| within.contains_focused(window, cx)) {
                return;
            }
            // Once around, and nothing in the window can have it.
            if now.is_none() || now == first {
                if let Some(from) = from {
                    window.focus(&from, cx);
                }
                return;
            }
            first = first.or(now);
        }
    }

    fn overlay_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = ev.keystroke.key.as_str();
        if key == "escape" {
            let in_entry = matches!(self.overlay, Some(Overlay::Settings(Page::Mods))) && self.leave_mods_page(window, cx);
            if !in_entry && !self.close_offered(window, cx) {
                self.leave_overlay(window, cx);
            }
            return true;
        }
        if matches!(self.overlay, Some(Overlay::Team)) {
            return self.messages_key(ev, window, cx);
        }
        if matches!(key, "pageup" | "pagedown") && !matches!(self.overlay, Some(Overlay::Palette(_) | Overlay::Work(_))) {
            let of_text = match &self.overlay {
                Some(Overlay::Give(giving)) => Some(&giving.scroll),
                Some(Overlay::Offer(reading)) => Some(&reading.scroll),
                _ => None,
            };
            page(of_text.unwrap_or(&cx.global::<Stops>().scroll), key == "pagedown");
            cx.notify();
            return true;
        }
        if matches!(self.overlay, Some(Overlay::Settings(Page::Mods))) && self.mods_key(key, window, cx) {
            return true;
        }
        if matches!(self.overlay, Some(Overlay::Settings(Page::Agents))) && self.agents_key(key, window, cx) {
            return true;
        }
        if matches!(self.overlay, Some(Overlay::Settings(Page::Servers))) && self.servers_key(key, window, cx) {
            return true;
        }
        match &self.overlay {
            // One choice for each press.
            Some(Overlay::Palette(_) | Overlay::New(_) | Overlay::Dialog(_) | Overlay::Menu { .. })
                if key == "enter" && ev.is_held =>
            {
                true
            }
            Some(Overlay::Palette(_)) => self.palette_key(key, window, cx),
            Some(Overlay::New(_)) => self.new_terminal_key(key, window, cx),
            Some(Overlay::Dialog(_)) => self.dialog_key(key, window, cx),
            Some(Overlay::Menu { .. }) => self.menu_key(key, window, cx),
            Some(Overlay::Settings(_)) => self.settings_key(key, window, cx),
            Some(Overlay::Questions(_)) => self.questions_key(key, window, cx),
            Some(Overlay::Work(_)) => self.work_key(key, window, cx),
            // Buttons: Tab, Enter and Space work by themselves.
            _ => false,
        }
    }

    fn new_terminal_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let can_split = self.can_split();
        let Some(Overlay::New(new)) = &mut self.overlay else { return false };
        let last = new.choices.len() - 1;
        let places: &[Place] = if can_split { &[Place::Tab, Place::Right, Place::Below] } else { &[Place::Tab] };
        let place = places.iter().position(|p| *p == new.place).unwrap_or(0);
        new.moved.set(matches!(key, "up" | "down"));
        match key {
            "up" => new.at = new.at.saturating_sub(1),
            "down" => new.at = (new.at + 1).min(last),
            "left" => new.place = places[place.saturating_sub(1)],
            "right" => new.place = places[(place + 1).min(places.len() - 1)],
            "enter" => {
                let at = new.at;
                self.start_from_list(at, window, cx);
            }
            digit => match digit.parse::<usize>() {
                Ok(n) if (1..=last + 1).contains(&n) => self.start_from_list(n - 1, window, cx),
                _ => return false,
            },
        }
        cx.notify();
        true
    }

    /// Whether there is a pane that can be split.
    pub fn can_split(&self) -> bool {
        self.open.as_ref().is_some_and(|o| o.layout.active().is_some())
    }

    pub fn start_from_list(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::New(new)) = &self.overlay else { return };
        let Some(choice) = new.choices.get(index).cloned() else { return };
        let (mut place, beside) = (new.place, new.beside.clone());
        self.close_overlay(window, cx);
        // Beside the pane it was asked for; if that is gone, in a tab of its own.
        if matches!(place, Place::Right | Place::Below) && !beside.is_some_and(|spot| self.to_front(&spot)) {
            place = Place::Tab;
        }
        self.change_startable(|this| this.settings.count_start(&choice.id));
        self.start_chosen(choice, place, window, cx);
    }

    /// Whether this row of a menu is seen and cannot be chosen: it would close a pinned tab, or its
    /// mod says so.
    pub fn is_off(&self, item: &MenuItem) -> bool {
        if let MenuItem::OfMod { row, .. } = item {
            return row.press.is_none();
        }
        let Some(open) = &self.open else { return false };
        let (command, what) = match item {
            MenuItem::For(command, id) => (*command, panes::tab_of(&open.layout, id).map(|(_, pane)| Panes::One(pane))),
            MenuItem::ForTab(command, spot) => (*command, self.pane_at(spot).map(|(_, pane)| Panes::Tab(pane))),
            _ => return false,
        };
        what.is_some_and(|what| pinned::stays(&open.layout, command, what))
    }

    fn menu_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Overlay::Menu { items, chosen, .. }) = &self.overlay else { return false };
        let at = *chosen;
        let is_on = |row: &usize| !self.is_off(&items[*row]);
        let to = match key {
            "up" => (0..at).rev().find(is_on),
            "down" => (at + 1..items.len()).find(is_on),
            "enter" => {
                let item = items[at].clone();
                self.run_menu_item(item, window, cx);
                return true;
            }
            _ => return false,
        };
        let Some(Overlay::Menu { chosen, .. }) = &mut self.overlay else { return false };
        *chosen = to.unwrap_or(at);
        cx.global::<Stops>().scroll.scroll_to_item(*chosen);
        cx.notify();
        true
    }

    /// The pointer is on this row: it is the chosen one, so that only one row is marked.
    pub fn point_at_item(&mut self, row: usize, cx: &mut Context<Self>) {
        if matches!(&self.overlay, Some(Overlay::Menu { items, .. }) if items.get(row).is_some_and(|item| self.is_off(item))) {
            return;
        }
        if let Some(Overlay::Menu { chosen, .. }) = &mut self.overlay
            && *chosen != row
        {
            *chosen = row;
            cx.notify();
        }
    }

    pub fn run_menu_item(&mut self, item: MenuItem, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_off(&item) {
            return;
        }
        // What is carried from over the terminals stays there meanwhile, as if its menu was left.
        match item {
            MenuItem::OfPart(Peeked::Messages, Deed::Carry) | MenuItem::OfMod { over: true, .. } => {
                self.leave_overlay(window, cx)
            }
            _ => self.close_overlay(window, cx),
        }
        match item {
            MenuItem::Run(command) => self.run(command, window, cx),
            MenuItem::For(command, id) => self.run_for(command, &id, window, cx),
            MenuItem::ForTab(command, spot) => self.run_for_tab(command, spot, window, cx),
            MenuItem::Open(address) => self.open_link(&address, cx),
            MenuItem::StartOver(id, going_on) => self.start_over(&id, going_on, true, window, cx),
            MenuItem::Continue(id) => self.start_over(&id, true, true, window, cx),
            MenuItem::View(id) => self.turn_view(&id, !self.is_chat(&id), window, cx),
            MenuItem::Prompts(id, at) => self.open_prompts(&id, at, window, cx),
            MenuItem::Prompt(id, row, _) => self.go_to_mark(&id, Kind::Prompt, row, cx),
            MenuItem::Place(id, kind, row, _) => self.go_to_mark(&id, kind, row, cx),
            MenuItem::Places(id, at) => self.open_places(&id, at, window, cx),
            MenuItem::PinLine(id, row) => {
                if let Some((view, _)) = self.views.get(&id) {
                    view.update(cx, |view, cx| view.turn_line_pin(row, cx));
                }
            }
            MenuItem::EndSharing { grants, .. } => self.end_shares(&grants, window, cx),
            MenuItem::OfPart(part, deed) => self.do_with_part(&part, deed, window, cx),
            MenuItem::OfMod { id, run, row, .. } => {
                if let Some(press) = row.press {
                    self.press_mod_row(&id, run, press, cx);
                }
            }
            MenuItem::RenameProject(path) => self.open_rename_project(path, window, cx),
            MenuItem::ShareProject(path) => self.open_share_project(&path, window, cx),
            MenuItem::MoveProject(path, side) => self.move_project(&path, side, window, cx),
            MenuItem::ForgetProject(path) => {
                let name = self.project_called(&path);
                self.open_overlay(Overlay::Forget { path, name }, window, cx);
            }
        }
    }

    fn project_called(&self, path: &Path) -> String {
        let key = weavr_types::workspace_key(path);
        self.projects().into_iter().find(|p| p.key == key).map(|p| p.name).unwrap_or_default()
    }

    /// Takes a project off the list; the question was asked before.
    pub fn forget_project(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let key = weavr_types::workspace_key(&path);
        let typed = self.typed();
        self.ask(Request::ForgetWorkspace { path }, window, cx, move |this, _, window, cx| {
            this.look.workspaces.retain(|w| weavr_types::workspace_key(&w.path) != key);
            if this.open.as_ref().is_some_and(|o| o.key == key) {
                if this.typed() != typed {
                    this.let_go(None, window, cx);
                }
                this.open = None;
                this.settings.project = None;
                this.open_something(window, cx);
            }
        });
    }

    /// A press beside what is open closes it, but not a question that is being written.
    pub fn press_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.overlay {
            Some(Overlay::Dialog(Dialog { about: About::Ask(_), field, .. })) if !field.read(cx).text().trim().is_empty() => {
                window.focus(&field.read(cx).focus.clone(), cx);
            }
            // The code is nowhere else.
            Some(Overlay::LiveCode) => window.focus(&self.panel.clone(), cx),
            Some(Overlay::Code(_)) if self.shows_a_code() => window.focus(&self.panel.clone(), cx),
            Some(Overlay::Menu { .. }) => self.leave_overlay(window, cx),
            _ => self.close_overlay(window, cx),
        }
    }

    fn dialog_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(dialog) = self.dialog_mut() else { return false };
        let last = dialog.found.len().checked_sub(1);
        match (key, last) {
            ("down", Some(last)) => dialog.at = Some(dialog.at.map_or(0, |i| (i + 1).min(last))),
            ("up", Some(_)) => dialog.at = dialog.at.and_then(|i| i.checked_sub(1)),
            // Like a shell: Tab writes the folder into the field and looks inside it.
            ("tab", Some(_)) => {
                let folder = dialog.found[dialog.at.unwrap_or(0)].clone();
                dialog.field.clone().update(cx, |f, cx| f.set(&folders::inside(&folder), cx));
            }
            ("enter", _) if dialog.field.read(cx).focus.is_focused(window) => {
                // A question from before is back in the field: this may be the Enter that opened it.
                let unread = matches!(dialog.about, About::Ask(_)) && dialog.field.read(cx).text() == dialog.begun;
                if unread && !self.steady("dialog") {
                    return true;
                }
                let Some(dialog) = self.dialog_mut() else { return true };
                if let Some(folder) = dialog.at.and_then(|i| dialog.found.get(i)).cloned() {
                    dialog.field.clone().update(cx, |f, cx| f.set(&folder.display().to_string(), cx));
                }
                self.finish_dialog(window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Does what the dialog is for; it stays open with the reason if that is refused.
    pub fn finish_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog_mut().filter(|d| !d.sent) else { return };
        let text = dialog.field.read(cx).text().trim().to_owned();
        let in_place = dialog.in_place;
        // It may show a name that nobody gave: that does not become one by itself.
        if in_place && text == dialog.begun {
            return self.close_overlay(window, cx);
        }
        let request = match dialog.about.clone() {
            About::Project => {
                match folders::project(&text) {
                    Some(path) => {
                        self.overlay = None;
                        self.first = None;
                        self.open_project(path, window, cx);
                    }
                    None if dialog.found.is_empty() => dialog.wrong = Some(t(cx, "project.no_folder")),
                    None => {
                        dialog.at = dialog.at.or(Some(0));
                        dialog.wrong = Some(t(cx, "project.which"));
                    }
                }
                cx.notify();
                return;
            }
            About::RenameTab(spot) => {
                let Some(index) = self.tab_at(&spot) else {
                    let gone = Some(t(cx, "rename.tab_gone"));
                    self.dialog_mut().into_iter().for_each(|dialog| dialog.wrong = gone.clone());
                    return cx.notify();
                };
                let tab = self.open.as_ref().and_then(|o| o.layout.tabs.get(index));
                let alias = |id: &str| self.terminal(id).map(|t| t.name.clone());
                let renames = tab.map(|tab| names_after_tab(tab, &text, alias)).unwrap_or_default();
                if let Some(tab) = self.open.as_mut().and_then(|o| o.layout.tabs.get_mut(index)) {
                    tab.title = (!text.is_empty()).then_some(text);
                }
                self.save_layout(window, cx);
                for (target, alias) in renames {
                    self.ask(Request::Rename { target, alias }, window, cx, |_, _, _, _| {});
                }
                self.close_overlay(window, cx);
                return;
            }
            // One that has a name from before, which could not be given any more, keeps it.
            About::RenameTerminal(_) if text == dialog.begun => return self.close_overlay(window, cx),
            About::RenameTerminal(target) => {
                if let Some(why) = why_no_name(&text) {
                    dialog.wrong = Some(t(cx, why));
                    return cx.notify();
                }
                Request::Rename { target, alias: text }
            }
            About::Describe(target) => Request::Describe { target, description: text },
            About::RenameDevice(_) if text == dialog.begun => return self.leave_overlay(window, cx),
            About::RenameDevice(browser) => Request::RemoteRename { browser, name: text },
            About::RenameProject(path) => Request::RenameWorkspace { path, title: text },
            About::Server => {
                self.desk.use_server(&text);
                return self.open_settings_page(Page::Team, window, cx);
            }
            About::Ask(share) => {
                Request::AskRemote { owner: share.owner, alias: share.name, session_id: share.id, text, tell: true }
            }
            About::Code { .. } if text.is_empty() => return,
            About::Code { with, own, .. } => Request::CodeEnter {
                code: PairCode(text),
                account: with.map(|with| with.account),
                device: own.map(|(device, _)| device),
            },
            About::CreateTeam => Request::TeamCreate { name: text },
            About::JoinTeam => Request::TeamJoin { invite: text },
            About::Invite => {
                let Some(team) = self.desk.team().map(|t| t.id.clone()) else { return };
                let login = text.trim_start_matches('@');
                Request::TeamInvite { team, login: (!login.is_empty()).then(|| login.to_owned()), expires_in_secs: None }
            }
        };
        let mut sent = Sent { window: self.opened, ..Sent::default() };
        if let Some(dialog) = self.dialog_mut() {
            dialog.sent = true;
            (sent.title, sent.of_team) = (dialog.title.clone(), dialog.about.of_team());
        }
        if in_place {
            // The old name is there again until the service says the new one, or why not.
            self.close_overlay(window, cx);
        }
        let asks = match &request {
            Request::AskRemote { owner, session_id, text, .. } => {
                Some(Begun { owner: owner.clone(), terminal: session_id.clone(), text: text.clone() })
            }
            _ => None,
        };
        self.on_its_way.extend(asks.clone());
        let invited = match &request {
            Request::TeamInvite { login, .. } => login.clone(),
            _ => None,
        };
        let joins = matches!(request, Request::TeamJoin { .. });
        let is_code = matches!(request, Request::CodeEnter { .. });
        self.try_ask(request, window, cx, move |this, reply, window, cx| match reply {
            Ok(reply) if let Some(question) = &asks => {
                let new = match &reply {
                    Response::Json { value } => asked::one(value),
                    _ => None,
                };
                let Some(new) = new else {
                    // It may have been sent: only the person sends it again.
                    this.did_not_arrive(question, cx);
                    return this.dialog_failed(&sent, super::shell::refusal("no_answer", cx), cx);
                };
                this.has_arrived(question, cx);
                let id = new.id.clone();
                this.asked.retain(|a| a.id != id);
                this.asked.insert(0, new);
                // It may have been closed meanwhile: then nothing opens by itself.
                if this.dialog_of(&sent).is_some() {
                    this.open_questions(Some(id), window, cx);
                }
            }
            Ok(reply) => {
                // Another window may be open by now: it stays.
                if this.dialog_of(&sent).is_some() {
                    this.leave_overlay(window, cx);
                }
                match reply {
                    Response::TeamInvited { link, .. } => {
                        this.desk.invite = Some(Invite { link: printable(&link), login: invited });
                    }
                    Response::Compared { account, login, computer } => {
                        this.have_compared(&account, &login, &computer, window, cx)
                    }
                    _ => {}
                }
                if joins {
                    this.say(t(cx, "team.joined"), None, false, cx);
                }
                if sent.of_team {
                    this.load_team(window, cx);
                }
            }
            Err(code) => {
                // Nothing was to be sent there.
                let why = if is_code { code_refusal(&code, cx) } else { super::shell::refusal(&code, cx) };
                if let Some(question) = &asks {
                    this.did_not_arrive(question, cx);
                }
                this.dialog_failed(&sent, why, cx);
            }
        });
    }

    /// The very window it was sent from, if that is still open.
    fn dialog_of(&mut self, sent: &Sent) -> Option<&mut Dialog> {
        match &mut self.overlay {
            Some(Overlay::Dialog(dialog)) if self.opened == sent.window => Some(dialog),
            _ => None,
        }
    }

    /// The dialog stays, with the reason; when it was closed meanwhile, that is said.
    fn dialog_failed(&mut self, sent: &Sent, why: SharedString, cx: &mut Context<Self>) {
        match self.dialog_of(sent) {
            Some(dialog) => {
                dialog.wrong = Some(why);
                dialog.sent = false;
            }
            None => self.say_about(&sent.title, why, cx),
        }
    }

    /// A refusal of something whose window is gone.
    pub fn say_about(&mut self, what: &str, why: SharedString, cx: &mut Context<Self>) {
        self.say(tf(cx, "told.about", &[("what", what), ("why", &why)]), None, true, cx);
    }

    /// The system's own window for choosing a folder.
    pub fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = gpui::PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
        let chosen = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update_in(cx, |this, window, cx| this.open_found(path, window, cx));
        })
        .detach();
    }

    /// A key in a project without terminals, or in the first run.
    fn empty_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = ev.keystroke.key.as_str();
        if self.open.is_none() {
            return self.dialog_key(key, window, cx);
        }
        if !self.focus.is_focused(window) {
            return false;
        }
        let choices = self.startable();
        self.empty_moved.set(matches!(key, "up" | "down"));
        let start = match key {
            "up" => {
                self.empty_at = self.empty_at.saturating_sub(1);
                None
            }
            "down" => {
                self.empty_at = (self.empty_at + 1).min(choices.len() - 1);
                None
            }
            "enter" => Some(self.empty_at),
            digit => match digit.parse::<usize>() {
                Ok(n) if n > 0 && n <= choices.len() => Some(n - 1),
                _ => return false,
            },
        };
        if let Some(choice) = start.and_then(|i| choices.get(i)).cloned() {
            let place = self.empty_place();
            self.start_chosen(choice, place, window, cx);
        }
        cx.notify();
        true
    }

    /// The empty pane that has the focus, or else a new tab.
    pub fn empty_place(&self) -> Place {
        self.open.as_ref().and_then(|o| o.layout.active()).map_or(Place::Tab, |tab| Place::Pane(tab.focus))
    }
}
