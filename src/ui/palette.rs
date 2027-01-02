//! The command list: goes to any terminal or project and runs any command by a part of its
//! name. Commands that share, end or answer only open the place where that is decided.
use std::cell::RefCell;
use std::path::PathBuf;

use gpui::{Context, Div, Entity, Role, ScrollHandle, SharedString, Window, div, prelude::*};
use weavr_app_model::keymap::{Command, TABLE};
use weavr_app_model::search;
use weavr_app_model::tree;
use weavr_app_model::watch::Mark;

use super::closing::Spot;
use super::field::Field;
use super::overlay::{Overlay, Page};
use super::part_menu::Deed;
use super::parts::{cut, icon, line, said_chosen, sign, small, wrap};
use super::peek::Peeked;
use super::settings_view::PAGES;
use super::shell::Shell;
use super::style::{c, t, theme, u};

pub struct Palette {
    pub field: Entity<Field>,
    pub at: usize,
    pub scroll: ScrollHandle,
    /// What was in use when it was opened: a command is for that.
    terminal: Option<String>,
    tab: Option<Spot>,
    /// What is marked on the screen. Its row may change while the list is open.
    pub marked: RefCell<Option<Act>>,
}

impl Palette {
    pub fn new(field: Entity<Field>, terminal: Option<String>, tab: Option<Spot>) -> Palette {
        Palette { field, at: 0, scroll: ScrollHandle::new(), terminal, tab, marked: RefCell::default() }
    }

    fn place(&self, items: &[Item]) -> usize {
        let marked = self.marked.borrow();
        let same = marked.as_ref().and_then(|act| items.iter().position(|item| item.act == *act));
        same.unwrap_or(self.at).min(items.len().saturating_sub(1))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Go(String),
    Run(Command),
    Open(PathBuf),
    Page(Page),
    /// One that ended: with its conversation, or anew.
    StartOver(String, bool),
    /// A question to the agent in a teammate's terminal, by its id.
    Ask(String),
    /// A terminal that a teammate shares live, by its id.
    Watch(String),
    /// Shows the panel of a mod, or hides it.
    Panel(String, bool),
    /// Makes that panel small, or gives it room of its own.
    Shrink(String, bool),
    /// Puts the list or a panel somewhere else.
    OfPart(Peeked, Deed),
    /// A command of a mod: the mod and the command.
    OfMod(String, String),
    /// Closes the window; what runs goes on.
    Leave,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub group: &'static str,
    pub label: SharedString,
    pub detail: SharedString,
    pub keys: String,
    /// The sign of a terminal's agent.
    pub mark: Option<Option<Mark>>,
    pub act: Act,
    /// What is searched, and other words for it.
    text: String,
    words: SharedString,
}

impl Shell {
    pub fn palette_items(&self, query: &str, cx: &gpui::App) -> Vec<Item> {
        let mut items = Vec::new();
        for terminal in tree::by_urgency(&self.terminals) {
            let word = terminal.mark.map(|m| t(cx, m.text()).to_string());
            let parts = [word, Some(self.project_of(terminal)), terminal.about.clone()];
            let detail = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
            items.push(Item {
                group: "palette.go",
                text: format!("{} {detail} {}", terminal.full_name(), terminal.agent.as_deref().unwrap_or_default()),
                label: terminal.full_name().into(),
                detail: detail.into(),
                keys: String::new(),
                mark: Some(terminal.mark),
                act: Act::Go(terminal.id.clone()),
                words: SharedString::default(),
            });
        }
        for ended in self.ended() {
            let project = self.projects().into_iter().find(|p| p.key == ended.project).map(|p| p.name).unwrap_or_default();
            let detail = format!("{} · {project}", t(cx, if ended.left { "tree.left" } else { "tree.ended" }));
            items.push(Item {
                group: "palette.go",
                text: format!("{} {detail}", ended.name),
                words: SharedString::default(),
                label: ended.name.into(),
                detail: detail.into(),
                keys: String::new(),
                mark: Some(None),
                act: Act::Go(ended.id),
            });
        }
        for share in self.their_shares() {
            let state = format!("{} · {}", t(cx, share.state), share.device);
            // To watch and to ask are two things, where both are shared.
            let watch = share.live.as_ref().map(|_| (Act::Watch(share.id.clone()), Some(t(cx, "theirs.watch"))));
            let ask = (share.may_ask || watch.is_none()).then(|| (Act::Ask(share.id.clone()), None));
            for (act, what) in watch.into_iter().chain(ask) {
                let detail = what.map_or(state.clone(), |what| format!("{what} · {state}"));
                items.push(Item {
                    group: "team.shared_with_you",
                    text: format!("{} {detail}", self.target(share)),
                    words: t(cx, "words.shares"),
                    label: self.target(share).into(),
                    detail: detail.into(),
                    keys: String::new(),
                    mark: None,
                    act,
                });
            }
        }
        let current = self.current();
        for (id, (key, how)) in current.iter().flat_map(|id| self.ways_on(id).into_iter().map(move |way| (id, way))) {
            let label = t(cx, key);
            items.push(Item {
                group: "palette.do",
                text: label.to_string(),
                words: if how { SharedString::default() } else { t(cx, "words.again") },
                label,
                detail: self.agent_name(id).into(),
                keys: String::new(),
                mark: None,
                act: Act::StartOver(id.clone(), how),
            });
        }
        for entry in TABLE.iter().filter(|e| self.possible(e.command) && self.leads_somewhere(e.command, cx)) {
            if matches!(entry.command, Command::GoToTab(_) | Command::Commands) {
                continue;
            }
            let label = self.command_words(entry.command, current.as_deref(), cx);
            items.push(Item {
                group: "palette.do",
                text: label.to_string(),
                label,
                detail: SharedString::default(),
                keys: entry.command.shortcut(),
                mark: None,
                act: Act::Run(entry.command),
                words: entry.command.words().map(|words| t(cx, words)).unwrap_or_default(),
            });
        }
        for (label, detail, words, act) in self.mod_commands(cx).into_iter().chain(self.part_commands(cx)).chain(elsewhere(cx)) {
            let (keys, mark) = (String::new(), None);
            items.push(Item { group: "palette.do", text: format!("{label} {detail}"), label, detail, keys, mark, act, words });
        }
        for project in self.projects().iter().filter(|p| self.open.as_ref().is_none_or(|o| o.key != p.key)) {
            let folder = project.folder.display().to_string();
            items.push(Item {
                group: "palette.open",
                text: format!("{} {folder}", project.name),
                label: project.name.clone().into(),
                detail: folder.into(),
                keys: String::new(),
                mark: None,
                act: Act::Open(project.folder.clone()),
                words: SharedString::default(),
            });
        }
        if query.trim().is_empty() {
            return items;
        }
        search::rank(query, items.into_iter(), |i| (i.text.as_str(), i.words.as_ref())).collect()
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let (terminal, tab) = match &self.overlay {
            Some(Overlay::Palette(palette)) => (palette.terminal.clone(), palette.tab.clone()),
            _ => (None, None),
        };
        self.close_overlay(window, cx);
        match act {
            Act::Go(id) => self.choose(&id, window, cx),
            Act::Run(command) => match (terminal, tab) {
                (Some(id), _) if command.is_for_terminal() => self.run_for(command, &id, window, cx),
                (_, Some(tab)) if command.is_for_tab() => self.run_for_tab(command, tab, window, cx),
                _ => self.run(command, window, cx),
            },
            Act::Page(page) => self.open_settings_page(page, window, cx),
            Act::StartOver(id, going_on) => self.start_over(&id, going_on, true, window, cx),
            Act::Ask(id) => self.choose_team_share(&id, window, cx),
            Act::Watch(id) => self.watch_theirs(&id, cx),
            Act::Panel(id, show) => self.show_panel(&id, show, window, cx),
            Act::Shrink(id, small) => self.shrink_panel(&id, small, window, cx),
            Act::OfPart(part, deed) => self.do_with_part(&part, deed, window, cx),
            Act::OfMod(id, command) => self.command_mod(&id, &command, cx),
            Act::Leave => self.leave(window, cx),
            Act::Open(path) => {
                self.round.end();
                self.open_project(path, window, cx);
            }
        }
    }

    pub fn palette_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(Overlay::Palette(palette)) = &self.overlay else { return false };
        let items = self.palette_items(palette.field.read(cx).text(), cx);
        let last = items.len().saturating_sub(1);
        let Some(Overlay::Palette(palette)) = &mut self.overlay else { return false };
        palette.at = palette.place(&items);
        match key {
            "up" => palette.at = palette.at.saturating_sub(1),
            "down" => palette.at = (palette.at + 1).min(last),
            "pageup" => palette.at = palette.at.saturating_sub(10),
            "pagedown" => palette.at = (palette.at + 10).min(last),
            "tab" => return true,
            "enter" => {
                if let Some(item) = items.get(palette.at) {
                    self.act(item.act.clone(), window, cx);
                }
                return true;
            }
            _ => return false,
        }
        palette.marked.replace(items.get(palette.at).map(|item| item.act.clone()));
        let headings = palette.field.read(cx).text().trim().is_empty();
        palette.scroll.scroll_to_item(if headings { row_of(&items, palette.at) } else { palette.at });
        cx.notify();
        true
    }

    pub fn draw_palette(&self, palette: &Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let query = palette.field.read(cx).text().to_owned();
        let items = self.palette_items(&query, cx);
        let searching = !query.trim().is_empty();
        let marked = palette.place(&items);
        palette.marked.replace(items.get(marked).map(|item| item.act.clone()));
        let height = (Self::height(window) - 190.).clamp(120., 470.);
        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        for (i, item) in items.iter().enumerate() {
            if !searching && (i == 0 || items[i - 1].group != item.group) {
                rows.push(small(cx).px(u(12.)).pt(u(8.)).pb(u(3.)).child(wrap(t(cx, item.group))).into_any_element());
            }
            let act = item.act.clone();
            // Not its place in the list, which changes while terminals come and go.
            let same = items[..i].iter().filter(|other| other.act == act).count();
            let id = (SharedString::from(format!("{act:?}")), same);
            let picture = match (&item.act, item.mark) {
                (_, Some(mark)) => sign(mark, 14., cx),
                (Act::Run(command), _) => icon(picture(*command), 14., c(t_.muted)),
                (Act::Ask(_), _) => icon("people", 14., c(t_.muted)),
                (Act::Watch(_), _) => icon("browser", 14., c(t_.muted)),
                (Act::OfPart(..), _) => icon("column", 14., c(t_.muted)),
                (Act::Panel(..) | Act::Shrink(..) | Act::OfMod(..), _) => icon("right", 14., c(t_.muted)),
                (Act::Page(_), _) => icon("settings", 14., c(t_.muted)),
                (Act::Leave, _) => icon("close", 14., c(t_.muted)),
                _ => icon("folder", 14., c(t_.muted)),
            };
            rows.push(
                row(id, i == marked, cx)
                    .aria_label(item.label.clone())
                    .aria_keyshortcuts(item.keys.clone())
                    .child(picture)
                    .child(cut(item.label.clone()).flex_none().max_w(u(380.)))
                    .child(cut(item.detail.clone()).flex_1().text_color(c(t_.muted)))
                    .child(small(cx).flex_none().child(item.keys.clone()))
                    .on_click(cx.listener(move |this, _, window, cx| this.act(act.clone(), window, cx)))
                    .into_any_element(),
            );
        }
        let nothing =
            items.is_empty().then(|| div().px(u(12.)).py(u(10.)).text_color(c(t_.muted)).child(wrap(t(cx, "palette.nothing"))));
        div()
            .w(u(660_f32.min(Self::width(window) - 32.)))
            .p(u(6.))
            .child(
                div()
                    .h(u(42.))
                    .px(u(12.))
                    .flex()
                    .items_center()
                    .gap(u(10.))
                    .text_size(u(15.))
                    .child(icon("find", 16., c(t_.muted)))
                    .child(palette.field.clone()),
            )
            .child(line(cx).mx(u(6.)).mb(u(4.)))
            .child(
                div()
                    .id("palette-list")
                    .role(Role::ListBox)
                    .max_h(u(height))
                    .overflow_y_scroll()
                    .track_scroll(&palette.scroll)
                    .children(rows)
                    .children(nothing),
            )
            .children(items.get(marked).map(|item| {
                let parts = [&item.label, &item.detail].into_iter().filter(|part| !part.is_empty()).map(|part| part.as_ref());
                said_chosen(parts.collect::<Vec<_>>().join(", "))
            }))
            .child(hints(&["hint.choose", "hint.do", "hint.close"], cx))
    }
}

/// What no command of the table does: the pages of the settings, and closing the window.
fn elsewhere(cx: &gpui::App) -> Vec<(SharedString, SharedString, SharedString, Act)> {
    let words = |page: Page| match page {
        Page::Look => "words.look",
        Page::Terminals => "words.terminals",
        Page::Agents => "words.agents",
        Page::Usage => "words.usage",
        Page::Artifacts => "words.artifacts",
        Page::Jobs => "words.jobs",
        Page::Servers => "words.servers",
        Page::Mods => "words.mods",
        Page::Alerts => "words.alerts",
        Page::Keyboard => "words.keyboard",
        Page::Team => "words.team",
        Page::Remote => "words.remote",
        Page::Updates => "words.updates",
        Page::Experimental => "words.experimental",
        Page::About => "words.about",
    };
    let page = |(page, name): &(Page, &str)| (t(cx, name), t(cx, "cmd.settings"), t(cx, words(*page)), Act::Page(*page));
    let leave = (t(cx, "leave.window"), SharedString::default(), t(cx, "words.leave"), Act::Leave);
    PAGES.iter().map(page).chain([leave]).collect()
}

/// The number of the drawn row that shows item `at`; every group has a heading above it.
fn row_of(items: &[Item], at: usize) -> usize {
    let before = items.iter().take(at + 1).zip(items.iter().skip(1).take(at));
    at + 1 + before.filter(|(a, b)| a.group != b.group).count()
}

fn picture(command: Command) -> &'static str {
    match command {
        Command::NewTerminal | Command::NewShellTab => "plus",
        Command::Find => "find",
        Command::EarlierPrompt => "up",
        Command::LaterPrompt => "down",
        Command::SplitRight
        | Command::SplitBelow
        | Command::Alone
        | Command::CarryPane
        | Command::OwnTab
        | Command::MovePane(_) => "split",
        Command::Share => "shared",
        Command::Pin | Command::PinTab | Command::PinLine | Command::Places => "pin",
        Command::OpenProject => "folder",
        Command::Questions => "question",
        Command::Team => "people",
        Command::Changes => "branch",
        Command::Settings => "settings",
        Command::ToggleColumn | Command::UsualPlaces | Command::FocusTree => "column",
        Command::CutBrowsers => "browser",
        Command::ClosePane | Command::CloseTab | Command::ToBackground | Command::CloseEndedTabs | Command::EndProgram => "close",
        _ => "right",
    }
}

/// A row of a list that can be chosen.
pub fn row(id: impl Into<gpui::ElementId>, chosen: bool, cx: &gpui::App) -> gpui::Stateful<Div> {
    let select = c(theme(cx).select);
    still_row(id, chosen, cx).cursor_pointer().hover(move |d| d.bg(select))
}

/// The same for one that cannot be chosen now, if it is not `chosen`.
pub fn still_row(id: impl Into<gpui::ElementId>, chosen: bool, cx: &gpui::App) -> gpui::Stateful<Div> {
    let t_ = theme(cx);
    div()
        .id(id)
        .role(Role::ListBoxOption)
        .aria_selected(chosen)
        .relative()
        .h(u(32.))
        .flex_none()
        .px(u(12.))
        .flex()
        .items_center()
        .gap(u(10.))
        .rounded(u(4.))
        .when(chosen, |d| {
            d.aria_active_descendant()
                .bg(c(t_.select))
                .child(div().absolute().left_0().top(u(5.)).bottom(u(5.)).w(u(3.)).bg(c(t_.accent)))
        })
}

/// The keys that work here, small, at the bottom of a list.
pub fn hints(keys: &[&str], cx: &gpui::App) -> Div {
    let words: Vec<_> = keys.iter().map(|k| div().child(wrap(t(cx, k)))).collect();
    small(cx).px(u(12.)).pt(u(8.)).pb(u(4.)).flex().flex_wrap().gap(u(14.)).children(words)
}
