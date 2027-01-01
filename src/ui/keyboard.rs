//! Who has the keyboard. Only the person moves it: a reply, a change from the terminal interface or
//! a service that comes back leaves it where it is. If that place is gone it goes nowhere, for the
//! rest of a line is not meant for the terminal beside it; a click or Esc gives it back.
use std::path::PathBuf;

use gpui::{Context, FocusHandle, KeyDownEvent, SharedString, Window};
use weavr_app_model::panes;
use weavr_types::workspace_key;

use super::closing::{Part, Spot};
use super::overlay::{Overlay, Page};
use super::sealed_view::Back;
use super::shell::{MESSAGE_SHOWN, Shell, in_front};
use super::style::{t, tf};

#[derive(Default)]
pub struct Keyboard {
    /// Counts what was typed into terminals and the search field.
    typed: u64,
    /// The place it was in is not there. `Some` holds the terminal that is expected again.
    adrift: Option<Option<String>>,
    /// Where Enter was pressed: the window over the terminals, and the part with the keyboard.
    enter: Option<(Option<u64>, Option<FocusHandle>)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keys {
    Terminal,
    /// The search, the folder of the first run, or a place that is gone for good.
    Field,
    /// Nothing in particular, as in a project without terminals.
    Window,
    /// A button, or whatever lies over the terminals.
    Part,
}

/// What has the keyboard, noted before something changes.
pub struct Held {
    pub terminal: Option<String>,
    keys: Keys,
}

/// Where the keyboard was before something took it for a while.
pub struct Away {
    from: Option<FocusHandle>,
    keys: Keys,
}

impl Held {
    pub fn by_terminal(&self) -> bool {
        self.keys == Keys::Terminal
    }
}

/// What a message offers besides going to a terminal.
#[derive(Debug, Clone, PartialEq)]
pub enum Offer {
    Open(PathBuf),
    Close(Spot, Part),
    /// Closed a moment ago, by its number.
    TakeBack(u64),
    /// The pin of a tab that was not closed.
    Unpin(Spot),
    /// More than there is room for: a title and its lines.
    Read(SharedString, Vec<SharedString>),
    /// What a teammate shares live, by the id of the terminal.
    Watch(String),
    /// To take a computer out of the account once more, by its id and name.
    TakeOut(String, String),
    /// The settings of terminals.
    Terminals,
    /// The page of what was published.
    Artifacts,
}

impl Shell {
    /// To compare with later: whether the person typed on after asking for something.
    pub fn typed(&self) -> u64 {
        self.keyboard.typed
    }

    pub fn note_typed(&mut self) {
        self.keyboard.typed += 1;
        self.touch();
    }

    /// The person went somewhere.
    pub fn found_keyboard(&mut self) {
        self.keyboard.adrift = None;
    }

    pub fn is_adrift(&self) -> bool {
        self.keyboard.adrift.is_some()
    }

    /// Takes the keyboard to a place where nothing is typed. Keys are caught before they arrive
    /// anywhere, but not the text of a word that is put together, as in Japanese.
    pub fn take_keyboard(&self, to: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> Away {
        let away = Away { from: window.focused(cx), keys: self.held(window, cx).keys };
        window.focus(to, cx);
        away
    }

    /// If that place went away meanwhile, the window finds out and it goes nowhere.
    pub fn give_keyboard_back(&self, away: &Away, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(away.from.as_ref().unwrap_or(&self.focus), cx);
    }

    pub fn held(&self, window: &Window, cx: &Context<Self>) -> Held {
        if let Some(away) = self.away() {
            return Held { terminal: self.keyboard.adrift.clone().flatten().or_else(|| self.current()), keys: away.keys };
        }
        let adrift = self.keyboard.adrift.as_ref().filter(|_| self.focus.is_focused(window));
        let first = self.first.as_ref().is_some_and(|first| first.field.read(cx).focus.is_focused(window));
        let keys = if self.overlay.is_some() {
            Keys::Part
        } else if first || self.finding(window, cx) || adrift.is_some_and(Option::is_none) {
            Keys::Field
        } else if adrift.is_some()
            || self.in_chat(window, cx)
            || self.views.values().any(|(view, _)| view.read(cx).focus.is_focused(window))
        {
            Keys::Terminal
        } else if self.focus.is_focused(window) || window.focused(cx).is_none() {
            Keys::Window
        } else {
            Keys::Part
        };
        Held { terminal: self.keyboard.adrift.clone().flatten().or_else(|| self.current()), keys }
    }

    /// Keeps the tab and the pane of that terminal in front in a layout that changed; `false` if
    /// it is not there any more.
    pub fn keep_pane(&mut self, held: &Held) -> bool {
        let (Some(id), Some(open)) = (&held.terminal, &mut self.open) else { return held.terminal.is_none() };
        let Some((tab, pane)) = panes::tab_of(&open.layout, id) else { return false };
        open.layout.active_tab = tab;
        open.layout.tabs[tab].focus = pane;
        true
    }

    /// Leaves the keyboard where it was; `there`: its terminal still has a pane.
    pub fn keep_keyboard(&mut self, held: &Held, there: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() || self.tree_focus.is_focused(window) || self.finding(window, cx) {
            return;
        }
        match held.keys {
            Keys::Field => self.let_go(None, window, cx),
            Keys::Terminal if !there => self.let_go(None, window, cx),
            Keys::Terminal | Keys::Window => self.focus_terminal(window, cx),
            Keys::Part => {}
        }
    }

    /// Before the views of the terminals are made anew.
    pub fn leave_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let held = self.held(window, cx);
        match held.keys {
            Keys::Terminal => self.let_go(held.terminal, window, cx),
            // The folder of the first run stays.
            Keys::Field if self.first.is_none() => self.let_go(None, window, cx),
            _ => {}
        }
    }

    /// No key does anything until the person says where to go on, or `back_to` is there again.
    pub fn let_go(&mut self, back_to: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let news = back_to.is_none() && self.keyboard.adrift != Some(None);
        self.keyboard.adrift = Some(back_to);
        window.focus(&self.focus.clone(), cx);
        if news {
            self.say(t(cx, "told.place_gone"), None, true, cx);
        }
        cx.notify();
    }

    /// A key that goes nowhere: it is said again why.
    pub fn goes_nowhere(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let Some(back_to) = self.keyboard.adrift.as_ref().filter(|_| self.focus.is_focused(window)) else { return false };
        let words = t(cx, "told.place_gone");
        if back_to.is_none() && self.messages.iter().all(|m| m.text != words) {
            self.say(words, None, true, cx);
        }
        true
    }

    /// Whether this is an Enter that is still held down since it was pressed somewhere else.
    pub fn enter_from_elsewhere(&mut self, ev: &KeyDownEvent, window: &Window, cx: &Context<Self>) -> bool {
        if ev.keystroke.key != "enter" {
            return false;
        }
        let here = (self.overlay.is_some().then_some(self.opened), window.focused(cx));
        if ev.is_held {
            return self.keyboard.enter.as_ref() != Some(&here);
        }
        self.keyboard.enter = Some(here);
        false
    }

    /// The window is not in front any more: an Enter that comes held is from another program.
    pub fn forget_enter(&mut self) {
        self.keyboard.enter = None;
    }

    /// Weavr was started once more, perhaps with a folder: there is one window. Somebody who works
    /// in it is told; else it was asked for from outside.
    pub fn started_again(&mut self, project: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let at_work = in_front(window) && self.open.is_some();
        window.activate_window();
        let Some(project) = project else { return };
        if !at_work {
            self.open_project(project, window, cx);
        } else if self.open.as_ref().is_some_and(|open| open.key != workspace_key(&project)) {
            self.offer_project(project, cx);
        }
    }

    pub fn offer_project(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let key = workspace_key(&path);
        let known = self.projects().into_iter().find(|p| p.key == key).map(|p| p.name);
        let name = known.unwrap_or_else(|| super::shell::folder_name(&path));
        self.offer(tf(cx, "told.can_open", &[("name", &name)]), Offer::Open(path), cx);
    }

    fn offer(&mut self, text: SharedString, offer: Offer, cx: &mut Context<Self>) {
        self.say_and_offer(text, offer, MESSAGE_SHOWN, cx);
    }

    pub fn offer_to_close(&mut self, spot: Spot, part: Part, names: &str, cx: &mut Context<Self>) {
        self.offer(tf(cx, "told.still_open", &[("name", names)]), Offer::Close(spot, part), cx);
    }

    /// A message was clicked.
    pub fn take_offer(&mut self, offer: Offer, window: &mut Window, cx: &mut Context<Self>) {
        let stays = match &offer {
            // What a design changed is looked at in the settings, where it was chosen.
            Offer::TakeBack(number) => self.last_placement().is_some_and(|last| last.number == *number),
            // It opens in the browser, and nothing here.
            Offer::Watch(_) => true,
            _ => false,
        };
        if !stays {
            self.overlay = None;
        }
        match offer {
            Offer::Open(path) => {
                self.round.end();
                self.open_project(path, window, cx);
            }
            Offer::Close(spot, Part::Tab) => self.close_tab_of(spot, window, cx),
            Offer::Close(spot, Part::Pane) => self.close_pane_at(spot, window, cx),
            Offer::TakeBack(number) => self.take_back(Some(number), window, cx),
            Offer::Unpin(spot) => self.pin_tab(&spot, false, window, cx),
            Offer::Watch(id) => self.watch_theirs(&id, cx),
            Offer::Read(title, lines) => self.open_overlay(Overlay::Read(title, lines), window, cx),
            Offer::Terminals => self.open_settings_page(Page::Terminals, window, cx),
            Offer::Artifacts => self.open_settings_page(Page::Artifacts, window, cx),
            Offer::TakeOut(device, name) => {
                self.ask_to_take_out(device, name, Back::Messages, window, cx);
            }
        }
    }
}
