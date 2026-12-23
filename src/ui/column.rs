//! The left column: the weave, every terminal under its project, and the way to everything else.
use std::collections::HashSet;

use gpui::{
    Context, Div, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, Role, SharedString, Stateful, Window, WindowControlArea,
    div, prelude::*,
};
use weavr_app_model::asked::{Asked, State};
use weavr_app_model::keymap::Command;
use weavr_app_model::tree::{self, Ended, Row, Terminal};
use weavr_app_model::watch::Mark;
use weavr_client::LinkState;

use super::overlay::{Page, project_menu};
use super::parts::{bar, cut, icon, icon_button, line, logo, sign, small, tip, wrap};
use super::shell::{Shell, TITLE_HEIGHT, now_ms};
use super::style::{c, t, tf, theme, u};
use super::team_shares::GROUP;

/// So many bars fit into the column.
pub const BARS: usize = 14;
/// The width of a bar and the gap beside it.
pub const BAR: f32 = 17.;

/// "4 min", as short as it can be said.
pub fn ago(since_ms: i64, now: i64, cx: &gpui::App) -> SharedString {
    let minutes = (now - since_ms).max(0) / 60_000;
    match minutes {
        0 => t(cx, "tree.now"),
        1..60 => tf(cx, "tree.minutes", &[("n", &minutes.to_string())]),
        60..2880 => tf(cx, "tree.hours", &[("n", &(minutes / 60).to_string())]),
        _ => tf(cx, "tree.days", &[("n", &(minutes / 1440).to_string())]),
    }
}

impl Shell {
    pub fn tree_rows(&self) -> Vec<Row> {
        let folded: HashSet<String> = self.settings.folded.iter().cloned().collect();
        let mut rows = tree::rows(&self.projects(), &self.terminals, &self.ended(), &folded);
        let shares = self.their_shares();
        if !shares.is_empty() {
            let folded = folded.contains(GROUP);
            rows.push(Row::TeamShares { count: shares.len(), folded });
            rows.extend(shares.iter().filter(|_| !folded).cloned().map(Row::Theirs));
        }
        rows
    }

    /// The row the keys are on: rows come and go while they rest there.
    pub fn tree_place(&self, rows: &[Row]) -> usize {
        let same = self.tree_on.as_ref().and_then(|on| rows.iter().position(|row| row.id() == *on));
        same.unwrap_or(self.tree_at).min(rows.len().saturating_sub(1))
    }

    pub fn put_tree_at(&mut self, at: usize, rows: &[Row]) {
        self.tree_at = at;
        self.tree_on = rows.get(at).map(Row::id);
    }

    pub fn draw_column(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let rows = self.tree_rows();
        let empty = rows.is_empty();
        let place = self.tree_place(&rows);
        let own = rows.iter().take_while(|row| !matches!(row, Row::TeamShares { .. })).count();
        let mut list: Vec<_> =
            rows.into_iter().enumerate().map(|(i, row)| self.draw_row(i, row, i == place, window, cx)).collect();
        let team = list.split_off(own);
        div()
            .w(u(Self::column_width(window)))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(c(t_.base))
            .border_r_1()
            .border_color(c(t_.line))
            .child(
                div()
                    .h(u(TITLE_HEIGHT))
                    .flex_none()
                    .pl(u(14.))
                    .pr(u(10.))
                    .flex()
                    .items_center()
                    .gap(u(9.))
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .flex()
                            .items_center()
                            .gap(u(9.))
                            .window_control_area(WindowControlArea::Drag)
                            .child(logo(26., cx))
                            .child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child("Weavr")),
                    )
                    .child(
                        icon_button("hide-column", "column", t(cx, "cmd.toggle_column"), cx)
                            .on_click(cx.listener(|this, _, window, cx| this.run(Command::ToggleColumn, window, cx))),
                    ),
            )
            .child(self.draw_find(cx))
            .child(self.draw_weave(BARS, cx).mx(u(14.)).mt(u(12.)).mb(u(4.)))
            .child(self.draw_counts(cx))
            .child(
                div()
                    .id("tree")
                    .role(Role::Tree)
                    .aria_label(t(cx, "tree.name"))
                    .track_focus(&self.tree_focus)
                    // Keys bring it the keyboard; a press on its empty part takes it from no terminal.
                    .on_any_mouse_down(|_, window, _| window.prevent_default())
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(u(6.))
                    .children(list)
                    .when(empty, |d| d.child(small(cx).px(u(8.)).py(u(4.)).child(wrap(t(cx, "tree.empty")))))
                    .child(
                        self.foot_row("open-project", "plus", t(cx, "cmd.open_project"), cx)
                            .mt(u(6.))
                            .text_color(c(t_.muted))
                            .on_click(cx.listener(|this, _, window, cx| this.run(Command::OpenProject, window, cx))),
                    )
                    .children(team),
            )
            .child(line(cx))
            .child(self.draw_foot(cx))
    }

    fn draw_find(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let keys = if self.settings.f1 { "F1" } else { "Ctrl+Shift+P" };
        div()
            .id("find")
            .role(Role::Button)
            .aria_label(t(cx, "palette.hint"))
            .mx(u(10.))
            .h(u(30.))
            .flex_none()
            .px(u(9.))
            .flex()
            .items_center()
            .gap(u(8.))
            .border_1()
            .border_color(c(t_.border))
            .rounded(u(5.))
            .text_color(c(t_.muted))
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .child(icon("find", 14., c(t_.muted)))
            .child(cut(t(cx, "palette.hint")).flex_1())
            .child(small(cx).flex_none().child(keys))
            .on_click(cx.listener(|this, _, window, cx| this.run(Command::Commands, window, cx)))
    }

    /// One bar for each terminal, the most pressing first, `most` at most.
    pub fn draw_weave(&self, most: usize, cx: &mut Context<Self>) -> Div {
        let bars: Vec<_> =
            tree::by_urgency(&self.terminals).into_iter().take(most).map(|t| (t.id.clone(), t.full_name(), t.mark)).collect();
        div().h(u(22.)).flex_none().flex().items_end().gap(u(4.)).children(bars.into_iter().map(|(id, name, mark)| {
            let word = mark.map(|m| t(cx, m.text())).unwrap_or_default();
            div()
                .id(SharedString::from(format!("bar-{id}")))
                .debug_selector(|| format!("bar {id}"))
                .role(Role::Button)
                .aria_label(format!("{name} {word}"))
                .tooltip(tip(if word.is_empty() { name } else { format!("{name}: {word}") }))
                .cursor_pointer()
                .hover(|d| d.opacity(0.75))
                .child(bar(mark, cx))
                .on_click(cx.listener(move |this, _, window, cx| this.choose(&id, window, cx)))
        }))
    }

    fn draw_counts(&self, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let counts = tree::counts(&self.terminals);
        let part = |n: usize, key: &'static str, colour: u32, is: fn(Mark) -> bool| {
            (n > 0).then(|| {
                let words = tf(cx, key, &[("n", &n.to_string())]);
                let weight = if key == "tree.waiting" { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
                div()
                    .id(key)
                    .role(Role::Button)
                    .aria_label(words.clone())
                    .text_color(c(colour))
                    .font_weight(weight)
                    .cursor_pointer()
                    .hover(|d| d.underline())
                    .child(wrap(words))
                    .on_click(cx.listener(move |this, _, window, cx| this.go_to_next(is, window, cx)))
            })
        };
        let parts = [
            part(counts.waiting, "tree.waiting", t_.warning, |m| m == Mark::Waiting),
            part(counts.working, "tree.working", t_.working, Mark::works),
            part(counts.finished, "tree.finished", t_.accent, |m| m == Mark::Done),
        ];
        let quiet = parts.iter().all(Option::is_none) && !self.terminals.is_empty();
        small(cx)
            .mx(u(14.))
            .mb(u(10.))
            .h(u(16.))
            .flex_none()
            .flex()
            .gap(u(12.))
            .whitespace_nowrap()
            .children(parts.into_iter().flatten())
            .when(quiet, |d| d.child(wrap(t(cx, "tree.quiet"))))
    }

    fn draw_row(&self, index: usize, row: Row, chosen: bool, window: &Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let t_ = theme(cx);
        let chosen = chosen && self.tree_focus.is_focused(window);
        // Not the place in the list: rows come and go.
        let id = SharedString::from(row.id());
        match row {
            Row::Project { project, running, folded } => {
                let (key, path, menu_path) = (project.key.clone(), project.folder.clone(), project.folder.clone());
                let open = self.open.as_ref().is_some_and(|o| o.key == project.key);
                div()
                    .id(id.clone())
                    .role(Role::TreeItem)
                    .aria_label(format!("{}, {}", project.name, tf(cx, "tree.running", &[("n", &running.to_string())])))
                    .aria_expanded(!folded)
                    .when(chosen, |d| d.aria_active_descendant())
                    .mt(u(6.))
                    .h(u(28.))
                    .px(u(8.))
                    .flex()
                    .items_center()
                    .gap(u(7.))
                    .rounded(u(4.))
                    .border_1()
                    .border_color(if chosen { c(t_.accent) } else { gpui::transparent_black() })
                    .cursor_pointer()
                    .hover(|d| d.bg(c(t_.select)))
                    .child(
                        div()
                            .id(format!("fold {id}"))
                            .child(icon(if folded { "right" } else { "down" }, 12., c(t_.muted)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.fold(&key, window, cx);
                            })),
                    )
                    .child(cut(project.name).flex_1().font_weight(FontWeight::SEMIBOLD).when(!open, |d| d.text_color(c(t_.text))))
                    .when(running > 0, |d| d.child(small(cx).flex_none().child(running.to_string())))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.round.end();
                        this.column_over = false;
                        this.open_project(path.clone(), window, cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.open_menu(project_menu(&menu_path), ev.position, window, cx);
                        }),
                    )
                    .into_any_element()
            }
            Row::Terminal(terminal) => self.draw_terminal_row(terminal, chosen, cx).into_any_element(),
            Row::Ended(ended) => self.draw_ended_row(ended, chosen, cx).into_any_element(),
            Row::TeamShares { count, folded } => self.draw_team_group(count, folded, chosen, cx).into_any_element(),
            Row::Theirs(share) => self.draw_team_share(&share, chosen, cx).into_any_element(),
            Row::Child { terminal, name } => small(cx)
                .id((id, index))
                .role(Role::TreeItem)
                .aria_label(name.as_ref().map_or_else(|| t(cx, "tree.child"), |n| format!("{n}, {}", t(cx, "tree.child")).into()))
                .when(chosen, |d| d.aria_active_descendant())
                .h(u(22.))
                .pl(u(46.))
                .pr(u(8.))
                .flex()
                .items_center()
                .cursor_pointer()
                .child(cut(name.map_or_else(|| t(cx, "tree.child"), SharedString::from)))
                .on_click(cx.listener(move |this, _, window, cx| this.choose(&terminal, window, cx)))
                .into_any_element(),
        }
    }

    fn draw_terminal_row(&self, terminal: Terminal, chosen: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let here = self.current().as_ref() == Some(&terminal.id);
        let open = self.open.as_ref().is_some_and(|o| o.key == terminal.project);
        let pressing = matches!(terminal.mark, Some(Mark::Waiting | Mark::Done));
        let name = terminal.full_name();
        // A quiet one has nothing to say but what works in it.
        let mut second = terminal.mark.map(|m| t(cx, m.text()).to_string()).unwrap_or_default();
        if let (Some(since), Some(_)) = (terminal.since, terminal.mark) {
            second.push_str(&format!(" · {}", ago(since, now_ms(), cx)));
        }
        let place = match terminal.tab {
            Some(tab) => self.tab_words(tab, cx),
            None if open => Some(t(cx, "tree.no_tab")),
            _ => None,
        };
        let (id, menu_for) = (terminal.id.clone(), terminal.id.clone());
        let agent = terminal.agent.clone();
        let state = terminal.mark.is_some().then(|| second.clone());
        let shared = terminal.shared.then(|| t(cx, "share.mark").to_string());
        let tab = place.as_ref().map(ToString::to_string);
        let said = [Some(name.clone()), state, agent.clone(), shared, tab];
        let said = said.into_iter().flatten().collect::<Vec<_>>().join(", ");
        tree_row(terminal.id.clone(), here, chosen, cx)
            .aria_label(said)
            .h(u(if agent.is_some() { 42. } else { 28. }))
            .child(sign(terminal.mark, 14., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(cut(name).line_height(u(18.)).when(here || pressing, |d| d.font_weight(FontWeight::SEMIBOLD)))
                    .when_some(agent, |d, agent| {
                        d.child(
                            small(cx)
                                .flex()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(
                                    div()
                                        .flex_none()
                                        .when(terminal.mark == Some(Mark::Waiting), |d| d.text_color(c(t_.warning)))
                                        .child(second),
                                )
                                .child(cut(if terminal.mark.is_some() { format!(" · {agent}") } else { agent })),
                        )
                    }),
            )
            .when(terminal.shared, |d| d.child(icon("shared", 13., c(t_.accent))))
            .children(place.map(|place| small(cx).flex_none().child(wrap(place))))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.open_terminal_menu(&menu_for, ev.position, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.choose(&id, window, cx)))
    }

    /// In words, for the number beside a project is another one: it counts terminals.
    fn tab_words(&self, tab: usize, cx: &gpui::App) -> Option<SharedString> {
        let several = self.open.as_ref().is_some_and(|o| o.layout.tabs.len() > 1);
        several.then(|| tf(cx, "tree.tab", &[("n", &(tab + 1).to_string())]))
    }

    /// Its last screen is still in its tab: dimmed, with what became of it in words.
    fn draw_ended_row(&self, ended: Ended, chosen: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let here = self.current().as_ref() == Some(&ended.id);
        let failed = ended.code.filter(|code| *code != 0 && !ended.left);
        let word = match failed {
            Some(code) => tf(cx, "tree.ended_code", &[("code", &code.to_string())]),
            None => t(cx, if ended.left { "tree.left" } else { "tree.ended" }),
        };
        let place = ended.tab.and_then(|tab| self.tab_words(tab, cx));
        let said = [Some(ended.name.clone().into()), Some(word.clone()), place.clone()];
        let said: Vec<SharedString> = said.into_iter().flatten().collect();
        let (id, menu_for, ended_id) = (ended.id.clone(), ended.id.clone(), ended.id);
        tree_row(ended_id, here, chosen, cx)
            .aria_label(said.join(", "))
            .h(u(42.))
            .text_color(c(t_.muted))
            .child(icon("sign-quiet", 14., c(t_.muted)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(cut(ended.name).line_height(u(18.)).when(here, |d| d.font_weight(FontWeight::SEMIBOLD)))
                    .child(small(cx).when(failed.is_some(), |d| d.text_color(c(t_.danger))).child(cut(word))),
            )
            .children(place.map(|place| small(cx).flex_none().child(wrap(place))))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.open_terminal_menu(&menu_for, ev.position, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.choose(&id, window, cx)))
    }

    fn foot_row(&self, id: &'static str, picture: &'static str, label: SharedString, cx: &Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .h(u(28.))
            .px(u(8.))
            .flex()
            .items_center()
            .gap(u(8.))
            .rounded(u(4.))
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .child(icon(picture, 16., c(t_.muted)))
            .child(cut(label).flex_1())
    }

    fn draw_foot(&self, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let waiting = self.questions.iter().filter(|q| q.needs_owner()).count();
        let connected = !matches!(self.look.link, None | Some(LinkState::Local));
        let team = match &self.look.link {
            None | Some(LinkState::Local) => "team.connect",
            Some(LinkState::Connected { .. }) => "team.online",
            Some(LinkState::Connecting) => "team.connecting",
            Some(LinkState::Disconnected { .. }) => "team.offline",
            Some(LinkState::Removed | LinkState::CredentialMissing) => "team.login_again",
        };
        let trouble = connected && !matches!(self.look.link, Some(LinkState::Connected { .. } | LinkState::Connecting));
        div()
            .flex_none()
            .p(u(6.))
            .when(connected, |d| {
                // A no is not an answer to read.
                let answered = |a: &&Asked| matches!(a.state, State::Answered { .. }) && self.unread.contains(&a.id);
                let answers = self.asked.iter().filter(answered).count();
                let (q, n) = (waiting.to_string(), answers.to_string());
                let label = match (waiting, answers) {
                    (0, 0) if self.unread.is_empty() => t(cx, "questions.title"),
                    (0, 0) => tf(cx, "asked.ended", &[("n", &self.unread.len().to_string())]),
                    (0, _) => tf(cx, "asked.unread", &[("n", &n)]),
                    (_, 0) => tf(cx, "questions.count", &[("n", &q)]),
                    _ => tf(cx, "asked.both", &[("q", &q), ("n", &n)]),
                };
                d.child(
                    self.foot_row("questions", "question", label, cx)
                        .when(waiting == 0 && answers > 0, |d| d.text_color(c(t_.accent)).font_weight(FontWeight::SEMIBOLD))
                        .when(waiting > 0, |d| d.text_color(c(t_.warning)).font_weight(FontWeight::SEMIBOLD))
                        .on_click(cx.listener(|this, _, window, cx| this.run(Command::Questions, window, cx))),
                )
            })
            .child(
                self.foot_row("team", "people", t(cx, team), cx)
                    .when(trouble, |d| d.text_color(c(t_.warning)))
                    .on_click(cx.listener(|this, _, window, cx| this.open_settings_page(Page::Team, window, cx))),
            )
            .child(
                self.foot_row("settings", "settings", t(cx, "cmd.settings"), cx)
                    .on_click(cx.listener(|this, _, window, cx| this.run(Command::Settings, window, cx))),
            )
    }

    pub fn fold(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set(window, cx, |s| {
            if s.folded.iter().any(|k| k == key) {
                s.folded.retain(|k| k != key);
            } else {
                s.folded.push(key.to_owned());
            }
        });
    }

    /// A key while the keyboard is in the tree; `false` if the tree has no use for it.
    pub fn tree_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let rows = self.tree_rows();
        let last = rows.len().saturating_sub(1);
        let at = self.tree_place(&rows);
        self.put_tree_at(at, &rows);
        match (ev.keystroke.key.as_str(), rows.get(at)) {
            ("up", _) => self.put_tree_at(at.saturating_sub(1), &rows),
            ("down", _) => self.put_tree_at((at + 1).min(last), &rows),
            ("home", _) => self.put_tree_at(0, &rows),
            ("end", _) => self.put_tree_at(last, &rows),
            ("left" | "right", Some(Row::Project { project, folded, .. })) => {
                if *folded == (ev.keystroke.key == "right") {
                    self.fold(&project.key.clone(), window, cx);
                }
            }
            ("left" | "right", Some(Row::TeamShares { folded, .. })) => {
                if *folded == (ev.keystroke.key == "right") {
                    self.fold(GROUP, window, cx);
                }
            }
            ("left", Some(_)) => {
                let up = rows[..at].iter().rposition(|r| matches!(r, Row::Project { .. } | Row::TeamShares { .. }));
                self.put_tree_at(up.unwrap_or(0), &rows);
            }
            ("enter", Some(Row::Project { project, .. })) => {
                self.column_over = false;
                self.round.end();
                self.open_project(project.folder.clone(), window, cx);
            }
            ("enter", Some(Row::TeamShares { .. })) => self.fold(GROUP, window, cx),
            ("enter", Some(Row::Theirs(share))) => self.choose_team_share(&share.id.clone(), window, cx),
            (
                "enter",
                Some(Row::Terminal(Terminal { id, .. }) | Row::Ended(Ended { id, .. }) | Row::Child { terminal: id, .. }),
            ) => self.choose(&id.clone(), window, cx),
            ("escape", _) => {
                self.column_over = false;
                self.focus_terminal(window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }
}

/// One terminal in the tree: `here` has the keyboard in the main area, `chosen` is where the keys
/// are in the tree.
pub fn tree_row(id: impl Into<gpui::ElementId>, here: bool, chosen: bool, cx: &gpui::App) -> Stateful<Div> {
    let t_ = theme(cx);
    div()
        .id(id)
        .role(Role::TreeItem)
        .aria_selected(here)
        .relative()
        .pl(u(24.))
        .pr(u(8.))
        .flex()
        .items_center()
        .gap(u(8.))
        .rounded(u(4.))
        .border_1()
        .border_color(if chosen { c(t_.accent) } else { gpui::transparent_black() })
        .cursor_pointer()
        .hover(|d| d.bg(c(t_.select)))
        .when(chosen, |d| d.aria_active_descendant())
        .when(here, |d| d.bg(c(t_.select)).child(div().absolute().left_0().top(u(4.)).bottom(u(4.)).w(u(3.)).bg(c(t_.accent))))
}
