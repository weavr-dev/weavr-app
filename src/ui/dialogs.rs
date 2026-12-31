//! The small windows: new terminal, one field, menu, end.
use gpui::{Context, Div, ElementId, FontWeight, Role, ScrollHandle, SharedString, Stateful, Window, div, prelude::*};
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::launch::Choice;

use super::closing::Leaving;
use super::marks::kind_key;
use super::overlay::{About, Dialog, MenuItem, NewTerminal, Overlay};
use super::palette::{hints, row, still_row};
use super::parts::{Kind, button, cut, icon, icon_button, said, said_chosen, small, wrap};
use super::shell::{Place, Shell};
use super::stops::{Stops, into_sight, stop};
use super::style::{c, t, tf, theme, u};

/// Wide enough for the longest row and its keys, in every language (`tests/fit.rs`).
pub const MENU_WIDTH: f32 = 300.;
/// The height of its rows, of one with a hint, and what a line between two groups adds.
const ROW: f32 = 28.;
const ROW_WITH_HINT: f32 = 42.;
const APART: f32 = 9.;

/// What a row of a menu says.
struct MenuWords {
    label: SharedString,
    /// What it does not do, where one might fear it.
    hint: Option<SharedString>,
    keys: SharedString,
    /// One of several of which one is so, and whether it is this one.
    is_so: Option<bool>,
    /// It is seen and cannot be chosen; the hint says why.
    is_off: bool,
}

impl From<SharedString> for MenuWords {
    fn from(label: SharedString) -> Self {
        Self { label, hint: None, keys: SharedString::default(), is_so: None, is_off: false }
    }
}

/// The body of a small window of this width.
pub fn body(width: f32) -> Div {
    div().w(u(width)).max_w_full().px(u(18.)).py(u(16.))
}

pub fn buttons() -> Div {
    div().mt(u(16.)).flex().flex_wrap().justify_end().gap(u(8.))
}

impl Shell {
    /// The first line of a small window: its title and the cross.
    pub fn draw_title(&self, title: SharedString, cx: &mut Context<Self>) -> Div {
        self.draw_title_with(title, None, cx)
    }

    /// With one more button before the cross.
    pub fn draw_title_with(&self, title: SharedString, more: Option<Stateful<Div>>, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap(u(12.))
            .mb(u(12.))
            .child(wrap(title).flex_1().text_size(u(16.)).line_height(u(22.)).font_weight(FontWeight::SEMIBOLD))
            .children(more)
            .child(icon_button("close-overlay", "close", t(cx, "button.close"), cx).on_click(cx.listener(
                |this, _, window, cx| match &this.overlay {
                    Some(Overlay::LiveCode) => this.leave_code(window, cx),
                    Some(Overlay::Code(_) | Overlay::Give(_) | Overlay::Offer(_) | Overlay::TakeOut { .. }) => {
                        this.leave_overlay(window, cx)
                    }
                    _ => this.close_overlay(window, cx),
                },
            )))
    }

    pub fn draw_new_terminal(&self, new: &NewTerminal, cx: &mut Context<Self>) -> Div {
        let title = tf(cx, "new.title", &[("project", &self.project_name())]);
        let places = [(Place::Tab, "new.tab"), (Place::Right, "new.right"), (Place::Below, "new.below")];
        let places = places.map(|(place, key)| (t(cx, key), new.place == place, place)).to_vec();
        // Without an agent the words are what one looks for, and stand by the list.
        let words = self.words_about_agents(&new.choices, cx);
        let (none, account) = if new.choices.iter().any(|choice| !choice.is_shell()) {
            (None, Some(words))
        } else {
            (Some(words).filter(|words| !words.is_empty()), None)
        };
        let places = self.can_split().then(|| {
            let choice = segments("where", places, cx, |this, place, _, cx| {
                if let Some(Overlay::New(new)) = &mut this.overlay {
                    new.place = place;
                }
                cx.notify();
            });
            let word = div().text_color(c(theme(cx).muted)).child(wrap(t(cx, "new.where")));
            div().mt(u(14.)).flex().items_center().gap(u(12.)).child(word).child(choice)
        });
        let scroll = new.moved.take().then(|| cx.global::<Stops>().scroll.clone());
        body(480.)
            .child(self.draw_title(title, cx))
            .child(self.draw_choices(&new.choices, Some(new.at), None, scroll, cx))
            .children(none.map(|words| wrap(words).mt(u(12.))))
            .children(places)
            .children(account.map(|words| small(cx).mt(u(14.)).child(wrap(words))))
            .child(hints(&["hint.digits", "hint.choose", "hint.where", "hint.start", "hint.close"], cx).px_0())
    }

    /// What can be started, by number: in `place`, or where the open list says. The chosen row is
    /// brought into sight in what is given as `scroll`.
    pub fn draw_choices(
        &self,
        choices: &[Choice],
        at: Option<usize>,
        place: Option<Place>,
        scroll: Option<ScrollHandle>,
        cx: &mut Context<Self>,
    ) -> Div {
        let t_ = theme(cx);
        let mut list = div().flex().flex_col();
        for (i, choice) in choices.iter().enumerate() {
            let label = choice.label.clone().map_or_else(|| t(cx, "new.shell"), SharedString::from);
            let used = self.settings.last_start.as_ref() == Some(&choice.id);
            list = list.child(
                row(("row", i), at == Some(i), cx)
                    .debug_selector(|| format!("start {i}"))
                    .aria_label(label.clone())
                    .h(u(38.))
                    .border_1()
                    .border_color(c(t_.line))
                    .rounded(u(0.))
                    .when(i > 0, |d| d.mt(u(-1.)))
                    .child(small(cx).w(u(14.)).flex_none().child((i + 1).to_string()))
                    .child(cut(label).flex_1())
                    .when(used, |d| d.child(small(cx).flex_none().child(wrap(t(cx, "new.last")))))
                    .children(scroll.clone().filter(|_| at == Some(i)).map(into_sight))
                    .on_click(cx.listener(move |this, _, window, cx| match place {
                        Some(place) => this.start_empty(i, place, window, cx),
                        None => this.start_from_list(i, window, cx),
                    })),
            );
        }
        list
    }

    /// Where a question goes and who sees it there.
    pub fn ask_words(dialog: &Dialog, cx: &gpui::App) -> Vec<SharedString> {
        let share = match &dialog.about {
            About::Ask(share) => share,
            About::Code { with: Some(with), .. } => return vec![tf(cx, "sealed.type_what", &[("who", &with.login)])],
            About::Code { .. } => return vec![t(cx, "sealed.type_own_what")],
            _ => return Vec::new(),
        };
        let who = [("who", share.owner.as_str()), ("device", share.device.as_str())];
        let nobody = share.has_no_agent().then(|| tf(cx, "asked.no_agent", &who));
        [tf(cx, "asked.about", &who)].into_iter().chain(nobody).collect()
    }

    pub fn draw_dialog(&self, dialog: &Dialog, cx: &mut Context<Self>) -> Div {
        let project = dialog.about == About::Project;
        let yes = match &dialog.about {
            About::Project => t(cx, "button.open"),
            About::Ask(_) => t(cx, "asked.send"),
            About::Code { .. } => t(cx, "sealed.type_yes"),
            About::CreateTeam => t(cx, "team.create_yes"),
            About::JoinTeam => t(cx, "team.join_yes"),
            About::Invite => t(cx, "team.invite_yes"),
            _ => t(cx, "button.save"),
        };
        // Before the question leaves this computer: where it goes, and who sees it there.
        let about = Self::ask_words(dialog, cx).into_iter().enumerate();
        let about = about.map(|(i, words)| {
            let above = if i == 0 { 10. } else { 6. };
            wrap(words).mt(u(above)).line_height(u(18.)).text_color(c(theme(cx).muted))
        });
        let about = about.collect::<Vec<_>>();
        let yes = button("finish", yes, Kind::Main, cx).on_click(cx.listener(|this, _, window, cx| {
            // A second click on what opened it may be on this button.
            if this.steady("dialog") {
                this.finish_dialog(window, cx);
            }
        }));
        let no = button("cancel", t(cx, "button.cancel"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, window, cx| this.leave_overlay(window, cx)));
        // The titles of these say what is made, not what is typed.
        let typed = matches!(dialog.about, About::CreateTeam | About::JoinTeam | About::Invite | About::Server);
        let label = typed.then(|| wrap(dialog.field.read(cx).name.clone()).mb(u(6.)).text_color(c(theme(cx).muted)));
        body(if project || !about.is_empty() { 560. } else { 440. })
            .child(self.draw_title(dialog.title.clone(), cx))
            .children(label)
            .child(self.draw_field(dialog, cx))
            .children(about)
            .child(buttons().child(no).child(yes))
    }

    /// The field with its Browse button, the folders that fit, and what was wrong.
    pub fn draw_field(&self, dialog: &Dialog, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let edge = if dialog.wrong.is_some() { t_.danger } else { t_.accent };
        let field = div()
            .flex_1()
            .min_w_0()
            .h(u(34.))
            .px(u(10.))
            .flex()
            .items_center()
            .bg(c(t_.screen))
            .border_1()
            .border_color(c(edge))
            .rounded(u(5.))
            .child(dialog.field.clone());
        let browse = (dialog.about == About::Project).then(|| {
            button("browse", t(cx, "button.browse"), Kind::Plain, cx)
                .h(u(34.))
                .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx)))
        });
        let mut found = div().mt(u(8.)).p(u(4.)).border_1().border_color(c(t_.line)).rounded(u(5.));
        for (i, folder) in dialog.found.iter().enumerate() {
            let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let parent = folder.parent().map(|p| p.display().to_string()).unwrap_or_default();
            let path = folder.clone();
            found = found.child(
                row(folder.display().to_string(), dialog.at == Some(i), cx)
                    .aria_label(name.clone())
                    .child(icon("folder", 14., c(t_.muted)))
                    .child(cut(name))
                    .child(cut(parent).flex_1().text_color(c(t_.muted)))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_found(path.clone(), window, cx))),
            );
        }
        let at = dialog.at.and_then(|at| dialog.found.get(at)).and_then(|folder| folder.file_name());
        div()
            .child(div().flex().gap(u(8.)).child(field).children(browse))
            .children(at.map(|name| said_chosen(name.to_string_lossy().into_owned())))
            .children(
                dialog
                    .wrong
                    .clone()
                    .map(|wrong| said(div().id("wrong"), wrong.clone()).child(wrap(wrong).mt(u(8.)).text_color(c(t_.danger)))),
            )
            .children((!dialog.found.is_empty()).then(|| found.child(hints(&["hint.choose", "hint.open"], cx))))
    }

    /// With its edges: it has to be known before it is drawn, to open inside the window.
    pub fn menu_height(&self, title: &SharedString, items: &[MenuItem], cx: &gpui::App) -> f32 {
        let one = |item| if self.menu_words(item, cx).hint.is_some() { ROW_WITH_HINT } else { ROW };
        let lines = items.windows(2).filter(|two| two[0].group() != two[1].group()).count() as f32;
        10. + if title.is_empty() { 0. } else { ROW } + items.iter().map(one).sum::<f32>() + lines * APART
    }

    pub fn draw_menu(&self, title: &SharedString, items: &[MenuItem], chosen: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        // A long one in a small window is scrolled; only its rows are, so they are counted from 0.
        let scroll = cx.global::<Stops>().scroll.clone();
        let mut rows = div().id("menu-rows").min_h_0().flex().flex_col().overflow_y_scroll().track_scroll(&scroll);
        for (i, item) in items.iter().enumerate() {
            let MenuWords { label, hint, keys, is_so, is_off } = self.menu_words(item, cx);
            let ends = matches!(item, MenuItem::For(Command::EndProgram, _) | MenuItem::EndSharing { .. })
                || matches!(item, MenuItem::OfMod { row, .. } if row.danger);
            let first = i > 0 && items[i - 1].group() != item.group();
            let view_of = if let MenuItem::View(id) = item { Some(id.clone()) } else { None };
            let item = item.clone();
            let words = div().flex_1().min_w_0().when(ends, |d| d.text_color(c(theme(cx).danger)));
            let words = words.child(cut(label.clone())).children(hint.clone().map(|hint| small(cx).child(cut(hint))));
            let words = words.when(is_off, |d| d.text_color(c(theme(cx).muted)));
            let line = if is_off { still_row(("row", i), false, cx).cursor_default() } else { row(("row", i), i == chosen, cx) };
            let line = line
                .role(if is_so.is_some() { Role::MenuItemRadio } else { Role::MenuItem })
                .when_some(is_so, |d, is_so| d.aria_toggled(is_so.into()))
                .aria_label(label)
                .when_some(hint.clone(), |d, hint| d.aria_description(hint))
                .h(u(if hint.is_some() { ROW_WITH_HINT } else { ROW }))
                .child(words)
                .when_some(view_of, |d, id| d.child(self.draw_view_switch("menu-view", &id, cx)))
                .when(is_so == Some(true), |d| d.child(icon("check", 14., c(theme(cx).accent))))
                // On every row they are more to read than the menu itself.
                .when(i == chosen && !keys.is_empty(), |d| d.child(small(cx).flex_none().child(wrap(keys))))
                .on_mouse_move(cx.listener(move |this, _, _, cx| this.point_at_item(i, cx)))
                .on_click(cx.listener(move |this, _, window, cx| this.run_menu_item(item.clone(), window, cx)));
            let apart = |d: Div| d.mt(u(4.)).pt(u(4.)).border_t_1().border_color(c(theme(cx).line));
            let apart = div().flex_none().when(first, apart);
            rows = rows.child(apart.when(first, |d| d.debug_selector(|| format!("menu line {i}"))).child(line));
        }
        let name = (!title.is_empty()).then(|| {
            let name = cut(title.clone()).font_weight(FontWeight::SEMIBOLD);
            div().h(u(ROW)).flex_none().px(u(12.)).flex().items_center().child(name)
        });
        div().id("menu").w(u(MENU_WIDTH)).p(u(4.)).flex().flex_col().children(name).child(rows)
    }

    /// Shorter than in the list of commands: whose menu it is stands above the rows.
    fn menu_words(&self, item: &MenuItem, cx: &gpui::App) -> MenuWords {
        let words = self.words_of(item, cx);
        if !self.is_off(item) {
            return words;
        }
        let hint = (!matches!(item, MenuItem::OfMod { .. })).then(|| t(cx, "menu.unpin_first"));
        MenuWords { hint, keys: SharedString::default(), is_off: true, ..words }
    }

    fn words_of(&self, item: &MenuItem, cx: &gpui::App) -> MenuWords {
        if let MenuItem::ForTab(Command::PinTab, spot) = item {
            let pinned = self.tab_at(spot).is_some_and(|tab| self.open.as_ref().is_some_and(|o| o.layout.tabs[tab].pinned));
            return t(cx, if pinned { "cmd.unpin_tab" } else { "cmd.pin_tab" }).into();
        }
        let (command, about) = match item {
            MenuItem::Run(command) | MenuItem::ForTab(command, _) => (*command, None),
            MenuItem::For(command, id) => (*command, Some(id.as_str())),
            MenuItem::MoveProject(_, side) => (Command::MoveProject(*side), None),
            MenuItem::StartOver(id, going_on) => {
                let ways = self.ways_on(id);
                let key = ways.iter().find(|(_, how)| how == going_on).map_or("pane.start_again", |(key, _)| key);
                return t(cx, key).into();
            }
            MenuItem::EndSharing { terminal, named, .. } => {
                let (label, hint) = self.sharing_words(terminal, *named, cx);
                return MenuWords { hint, ..label.into() };
            }
            MenuItem::OfPart(part, deed) => {
                let (label, is_so) = self.deed_words(part, *deed, cx);
                return MenuWords { is_so, ..label.into() };
            }
            MenuItem::OfMod { row, .. } => return SharedString::from(row.title.clone()).into(),
            MenuItem::Open(address) => return tf(cx, "link.open", &[("address", address)]).into(),
            MenuItem::Prompts(..) => return t(cx, "menu.prompts").into(),
            MenuItem::Prompt(_, _, text) => return text.clone().into(),
            MenuItem::Places(..) => return t(cx, "cmd.places").into(),
            MenuItem::Place(_, kind, _, text) => {
                return MenuWords { hint: Some(t(cx, kind_key(*kind))), ..text.clone().into() };
            }
            MenuItem::PinLine(id, row) => {
                let pinned = self.views.get(id).is_some_and(|(view, _)| view.read(cx).is_pinned(*row));
                let words = t(cx, if pinned { "cmd.unpin_line" } else { "cmd.pin_line" });
                return MenuWords { keys: Command::PinLine.shortcut().into(), ..words.into() };
            }
            MenuItem::Continue(id) => return SharedString::from(self.agent_name(id)).into(),
            MenuItem::View(id) => {
                return MenuWords { hint: self.view_waits(id).map(|why| t(cx, why)), ..t(cx, "chat.view").into() };
            }
            MenuItem::RenameProject(_) => return t(cx, "menu.rename").into(),
            MenuItem::ShareProject(_) => return t(cx, "menu.share").into(),
            MenuItem::ForgetProject(_) => return t(cx, "project.forget").into(),
        };
        let ended = about.is_some_and(|id| self.has_ended(id));
        let (key, hint) = match command {
            Command::RenameTerminal | Command::RenameTab => ("menu.rename", None),
            Command::Describe => ("menu.describe", None),
            Command::Share => ("menu.share", None),
            Command::Pin if about.is_some_and(|id| self.is_pinned(id)) => ("menu.unpin", None),
            Command::Pin => ("menu.pin", None),
            Command::Find => ("menu.find", None),
            Command::Alone if self.alone.is_some() => ("menu.all_panes", None),
            Command::Alone => ("menu.alone", None),
            Command::CarryPane | Command::CarryTab => ("menu.carry", None),
            Command::MoveTab(Side::Left) | Command::MovePane(Side::Left) => ("menu.move_left", None),
            Command::MoveTab(_) | Command::MovePane(Side::Right) => ("menu.move_right", None),
            Command::MoveProject(Side::Up) | Command::MovePane(Side::Up) => ("menu.move_up", None),
            Command::MoveProject(_) | Command::MovePane(Side::Down) => ("menu.move_down", None),
            Command::ToBackground if about.is_some() => ("menu.background", Some("menu.keeps_running")),
            Command::ToBackground => ("menu.background", Some("menu.keep_running")),
            Command::ClosePane if !ended => ("menu.close_pane", None),
            Command::CloseTab => ("menu.close_tab", None),
            _ => return MenuWords { keys: command.shortcut().into(), ..self.command_words(command, about, cx).into() },
        };
        MenuWords { hint: hint.map(|key| t(cx, key)), keys: command.shortcut().into(), ..t(cx, key).into() }
    }

    pub fn draw_end(&self, id: &str, name: &str, cx: &mut Context<Self>) -> Div {
        let id = id.to_owned();
        let yes = button("end", t(cx, "end.yes"), Kind::Danger, cx).on_click(cx.listener(move |this, _, window, cx| {
            if !this.steady("sure") {
                return;
            }
            this.close_overlay(window, cx);
            this.end_program(id.clone(), window, cx);
        }));
        self.draw_sure(tf(cx, "end.title", &[("name", name)]), t(cx, "end.what"), yes, cx)
    }

    /// End it, let it go on in the background, or leave it open.
    pub fn draw_close(&self, leaving: &Leaving, cx: &mut Context<Self>) -> Div {
        let runs = !leaving.running.is_empty();
        let words = t(cx, if runs { "close.end" } else { "button.close" });
        let answer = |this: &mut Shell, ends: bool, window: &mut Window, cx: &mut Context<Shell>| {
            if !this.steady("sure") {
                return;
            }
            let Some(Overlay::Close(leaving)) = this.overlay.take() else { return };
            this.close_overlay(window, cx);
            if ends {
                this.end_and_close(&leaving, window, cx);
            } else {
                this.close_now(&leaving.spot, leaving.part, window, cx);
            }
        };
        let end = button("close", words, Kind::Danger, cx);
        let end = end.on_click(cx.listener(move |this, _, window, cx| answer(this, true, window, cx)));
        let keep = runs.then(|| {
            let keep = button("keep", t(cx, "close.keep"), Kind::Plain, cx);
            keep.on_click(cx.listener(move |this, _, window, cx| answer(this, false, window, cx)))
        });
        let lines = leaving.lines.iter().map(|line| wrap(line.clone()).line_height(u(19.)));
        body(440.)
            .child(self.draw_title(tf(cx, "close.title", &[("name", &leaving.names)]), cx))
            .child(div().flex().flex_col().gap(u(4.)).children(lines))
            .child(buttons().child(end).children(keep).child(self.draw_cancel(cx)))
    }

    pub fn draw_forget(&self, path: &std::path::Path, name: &str, cx: &mut Context<Self>) -> Div {
        let path = path.to_owned();
        let yes =
            button("forget", t(cx, "project.forget"), Kind::Danger, cx).on_click(cx.listener(move |this, _, window, cx| {
                if !this.steady("sure") {
                    return;
                }
                this.close_overlay(window, cx);
                this.forget_project(path.clone(), window, cx);
            }));
        self.draw_sure(tf(cx, "project.forget_title", &[("name", name)]), t(cx, "project.forget_what"), yes, cx)
    }

    /// A question before something that cannot be undone. The keyboard is on Cancel.
    pub fn draw_sure(&self, title: SharedString, what: SharedString, yes: Stateful<Div>, cx: &mut Context<Self>) -> Div {
        body(440.)
            .child(self.draw_title(title, cx))
            .child(wrap(what).line_height(u(19.)))
            .child(buttons().child(yes).child(self.draw_cancel(cx)))
    }

    /// Something to read. The keyboard is on Close.
    pub fn draw_read(&self, title: &SharedString, lines: &[SharedString], cx: &mut Context<Self>) -> Div {
        let close = button("read", t(cx, "button.close"), Kind::Plain, cx)
            .track_focus(&self.panel)
            .on_click(cx.listener(|this, _, window, cx| this.leave_overlay(window, cx)));
        let lines = lines.iter().map(|line| wrap(line.clone()).line_height(u(19.)));
        body(440.)
            .child(self.draw_title(title.clone(), cx))
            .child(div().flex().flex_col().gap(u(4.)).children(lines))
            .child(buttons().child(close))
    }

    /// The button that has the keyboard when a question is asked.
    pub fn draw_cancel(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        button("cancel", t(cx, "button.cancel"), Kind::Plain, cx)
            .track_focus(&self.panel)
            .on_click(cx.listener(|this, _, window, cx| this.leave_overlay(window, cx)))
    }
}

/// A choice between sentences, one below the other. `closed`: those that cannot be chosen now; they
/// are seen all the same, with the reason.
pub fn sentences<T: Clone + 'static>(
    id: &'static str,
    options: Vec<(SharedString, bool, T)>,
    closed: Vec<(SharedString, SharedString)>,
    cx: &mut Context<Shell>,
    choose: impl Fn(&mut Shell, T, &mut Window, &mut Context<Shell>) + Copy + 'static,
) -> Div {
    let t_ = theme(cx);
    let ring = |chosen: bool, colour: u32| {
        let ring = div().mt(u(3.)).flex_none().size(u(12.)).rounded_full().border_1().border_color(c(colour));
        let dot = || div().size(u(6.)).rounded_full().bg(c(t_.accent));
        ring.flex().items_center().justify_center().children(chosen.then(dot))
    };
    let row = |id: ElementId| {
        let row = div().id(id).role(Role::RadioButton).px(u(9.)).py(u(5.)).flex().gap(u(8.));
        row.line_height(u(18.)).border_1().border_color(gpui::transparent_black())
    };
    let mut out = div().flex_1().min_w_0().border_1().border_color(c(t_.border)).rounded(u(5.)).overflow_hidden();
    for (label, chosen, value) in options {
        let id: ElementId = SharedString::from(format!("{id} {label}")).into();
        let option = row(id.clone())
            .debug_selector(|| format!("choice {label}"))
            .aria_label(label.clone())
            .aria_selected(chosen)
            .focus_visible(|d| d.border_color(c(t_.text)))
            .cursor_pointer()
            .when(chosen, |d| d.bg(c(t_.select)).font_weight(FontWeight::SEMIBOLD))
            .when(!chosen, |d| d.text_color(c(t_.muted)))
            .child(ring(chosen, if chosen { t_.accent } else { t_.border }))
            .child(wrap(label).flex_1())
            .on_click(cx.listener(move |this, _, window, cx| choose(this, value.clone(), window, cx)));
        out = out.child(stop(option, id, cx));
    }
    for (label, why) in closed {
        // No stop for the keyboard: there is nothing to press. A screen reader reads why.
        let words = div().flex_1().min_w_0().child(wrap(label.clone())).child(small(cx).child(wrap(why.clone())));
        let option = row(SharedString::from(format!("{id} closed {label}")).into())
            .debug_selector(|| format!("closed {label}"))
            .aria_label(format!("{label}. {why}"))
            .aria_selected(false)
            .text_color(c(t_.muted))
            .child(ring(false, t_.line))
            .child(words);
        out = out.child(option);
    }
    out
}

/// A choice between a few words side by side.
pub fn segments<T: Clone + 'static>(
    id: &'static str,
    options: Vec<(SharedString, bool, T)>,
    cx: &mut Context<Shell>,
    choose: impl Fn(&mut Shell, T, &mut Window, &mut Context<Shell>) + Copy + 'static,
) -> Div {
    let t_ = theme(cx);
    let mut out = div().flex().flex_wrap().border_1().border_color(c(t_.border)).rounded(u(5.)).overflow_hidden();
    let mut seen = Vec::new();
    for (label, chosen, value) in options {
        // Not its place: another one can take that between the press and the release.
        let same = seen.iter().filter(|other| **other == label).count();
        seen.push(label.clone());
        let id: ElementId = (SharedString::from(format!("{id} {label}")), same).into();
        let option = div()
            .id(id.clone())
            .debug_selector(|| format!("choice {label}"))
            .role(Role::RadioButton)
            .aria_label(label.clone())
            .aria_selected(chosen)
            // One that is longer than there is room for takes a second line: all of it has to be read.
            .max_w_full()
            .px(u(12.))
            .py(u(5.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(c(t_.text)))
            .cursor_pointer()
            .when(chosen, |d| d.bg(c(t_.select)).font_weight(FontWeight::SEMIBOLD))
            .when(!chosen, |d| d.text_color(c(t_.muted)))
            .child(label)
            .on_click(cx.listener(move |this, _, window, cx| choose(this, value.clone(), window, cx)));
        out = out.child(stop(option, id, cx));
    }
    out
}
