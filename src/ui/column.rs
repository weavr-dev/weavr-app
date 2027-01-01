//! The left column: the weave, every terminal under its project, and the way to everything else.
use std::path::Path;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, Rems, Role, SharedString,
    Stateful, Window, WindowControlArea, div, prelude::*, px,
};
use weavr_app_model::asked::{Asked, State};
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::mac::{MAC, beside_strip, name_fits};
use weavr_app_model::places::{Needs, USUAL_COLUMN, can_pull_shares, shares_full};
use weavr_app_model::sealed;
use weavr_app_model::settings::Strip;
use weavr_app_model::tree::{self, Ended, Group, Row, Terminal, Wanted};
use weavr_app_model::watch::Mark;
use weavr_client::LinkState;
use weavr_types::workspace_key;

use super::agents::badge;
use super::mac;
use super::moving::{Grip, Thing};
use super::overlay::About;
use super::parts::{bar, cut, icon, icon_button, line, logo, sign, small, tip, wrap};
use super::peek::Peeked;
use super::pulling::Line;
use super::sealed_view::asks_sign;
use super::shell::{Shell, TITLE_HEIGHT, folder_name, now_ms};
use super::sides::lined;
use super::strip::{self, CORNER, Little, letters, little_heading, little_row};
use super::style::{c, t, tf, theme, u};
use super::team_shares::GROUP;

/// So many bars at most, where the weave is in the title bar.
pub const BARS: usize = 14;
/// Beside what is in the column.
const SIDE: f32 = 14.;
/// The width of a bar and the gap beside it.
pub const BAR: f32 = 17.;
/// What is above the lists: the title, the field, the weave and the counts.
pub const LIST_TOP: f32 = TITLE_HEIGHT + 30. + 38. + 26.;
const FOOT_ROW: f32 = 28.;
pub const ABOVE_HEADING: f32 = 6.;
pub const BELOW_HEADING: f32 = 2.;
/// Below the last row of a list.
const BELOW_ROWS: f32 = 6.;
/// The team's part while it is folded.
const TEAM_HEADING: f32 = shares_full(0) - BELOW_ROWS;
/// The line that says that there are no workspaces.
const NOTHING: f32 = 24.;
/// How far a helper stands to the right of its starter, and how often at most.
const BELOW: f32 = 14.;
const DEEPEST: usize = 3;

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
    /// What is to have a row. A service that does not say where agents are would leave none.
    fn wanted(&self) -> Wanted<'_> {
        let s = &self.settings;
        let only_agents = s.only_agents && self.look.agents.is_some();
        Wanted { folded: &s.folded, pinned: &s.pinned, only_agents, group_work: s.group_work, open_work: &s.open_work }
    }

    pub fn tree_rows(&self) -> Vec<Row> {
        let wanted = self.wanted();
        let mut rows = tree::rows(&self.projects(), &self.terminals, &self.ended(), &wanted);
        let shares = self.their_shares();
        if !shares.is_empty() {
            let folded = wanted.folded.iter().any(|key| key == GROUP);
            rows.push(Row::TeamShares { count: shares.len(), folded });
            rows.extend(shares.iter().filter(|_| !folded).cloned().map(Row::Theirs));
        }
        rows
    }

    /// What its parts take when nothing is scrolled.
    pub fn column_needs(&self) -> Needs {
        let rows = self.tree_rows();
        let own = rows.iter().take_while(|row| !matches!(row, Row::TeamShares { .. })).count();
        let team = match rows.get(own) {
            Some(Row::TeamShares { folded: true, .. }) => TEAM_HEADING,
            Some(_) => shares_full(rows.len() - own - 1),
            None => 0.,
        };
        // A heading has more above it than below, and of two margins the wider one counts.
        let mut tree = if own == 0 { NOTHING } else { 0. };
        for (at, row) in rows[..own].iter().enumerate() {
            let above = if row.is_heading() { ABOVE_HEADING } else { 0. };
            let before = at.checked_sub(1).is_some_and(|at| rows[at].is_heading());
            tree += row.height(self.settings.only_titles) + above.max(if before { BELOW_HEADING } else { 0. });
        }
        let tree = tree + ABOVE_HEADING + FOOT_ROW + BELOW_ROWS;
        Needs { tree, team, mods: self.mods.with_panel().count() }
    }

    /// The row the keys are on: rows come and go while they rest there.
    pub fn tree_place(&self, rows: &[Row]) -> usize {
        let is_on = |row: &Row| self.tree_on.as_ref() == Some(&row.id());
        // Work without a name can look like the piece beside it: then the place says which one.
        let there = rows.get(self.tree_at).is_some_and(is_on);
        let same = if there { None } else { rows.iter().position(is_on) };
        same.unwrap_or(self.tree_at).min(rows.len().saturating_sub(1))
    }

    pub fn put_tree_at(&mut self, at: usize, rows: &[Row]) {
        self.tree_at = at;
        self.tree_on = rows.get(at).map(Row::id);
    }

    pub fn draw_column(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let width = self.column_width(window);
        let bars = ((width - 2. * SIDE + 4.) / BAR).max(1.) as usize;
        let peeks = self.peeks_at(&Peeked::Column);
        let has_room = self.has_room(&Peeked::Column, window);
        let (id, picture, label) = match (peeks, has_room) {
            // It was asked for and stays until something else is pressed.
            (_, false) if self.column_over => ("hide column", "column", "column.hide"),
            (true, false) => ("no room column", "pin", "column.no_room"),
            (true, true) => ("pin column", "pin", "column.pin"),
            _ if self.settings.strip == Strip::Hidden => ("hide column", "column", "column.hide"),
            _ => ("hide column", "column", "column.shrink"),
        };
        let no_use = id == "no room column";
        // On a Mac the window's own buttons are there, wherever it begins.
        let left = beside_strip(MAC, window.is_fullscreen(), self.column_room(window).x).max(14.);
        let list = Peeked::Column;
        lined(div(), self.settings.list_side)
            .debug_selector(|| "column".into())
            .relative()
            .w(u(width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(c(t_.base))
            .border_color(c(if peeks { t_.border } else { t_.line }))
            .child(
                self.opens_part_menu(mac::moves_window(div()), &list, cx)
                    .h(u(TITLE_HEIGHT))
                    .flex_none()
                    .pl(u(left))
                    .pr(u(10.))
                    .flex()
                    .items_center()
                    .gap(u(9.))
                    .child(
                        // The sign and the name take the list, what is beside them the window.
                        self.takes_part(mac::keeps_press(div()), &list, cx)
                            .debug_selector(|| "hold of the list".into())
                            .min_w_0()
                            .overflow_hidden()
                            .h_full()
                            .flex()
                            .items_center()
                            .gap(u(9.))
                            .cursor_grab()
                            .child(logo(26., cx))
                            .when(name_fits(width, left), |d| {
                                d.child(div().text_size(u(14.)).font_weight(FontWeight::SEMIBOLD).child("Weavr"))
                            }),
                    )
                    .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
                    .child(mac::keeps_press(self.part_menu_button(&list, cx)))
                    .child(
                        mac::keeps_press(icon_button(id, picture, t(cx, label), cx))
                            .debug_selector(|| id.into())
                            .tooltip(tip(t(cx, label)))
                            .map(|d| match no_use {
                                true => d.opacity(0.5),
                                false => {
                                    d.on_click(cx.listener(|this, _, window, cx| this.run(Command::ToggleColumn, window, cx)))
                                }
                            }),
                    ),
            )
            .child(self.draw_find(width, cx))
            .child(self.draw_weave(bars, cx).mx(u(SIDE)).mt(u(12.)).mb(u(4.)))
            .child(self.draw_counts(cx))
            .child(self.draw_lists(None, window, cx))
            .children(self.draw_mods_part(None, window, cx))
            .child(line(cx))
            .children(self.draw_used(None, window, cx))
            .child(self.draw_foot(None, cx))
            .children(self.faded(&list, cx))
            .child(self.draw_edge(self.column_beside(window), cx))
    }

    /// The rows. A strip has the same ones at the same heights, and scrolls with them: nothing moves
    /// up or down when it widens.
    pub fn draw_lists(&self, strip: Option<Strip>, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let rows = self.tree_rows();
        let empty = rows.is_empty();
        let place = self.tree_place(&rows);
        let here = self.current();
        if self.row_in_sight.replace(here.clone()) != here
            && let Some(at) = here.and_then(|here| rows.iter().position(|row| row.id() == here))
        {
            self.tree_scroll.scroll_to_item(at);
        }
        let own = rows.iter().take_while(|row| !matches!(row, Row::TeamShares { .. })).count();
        let folded = matches!(rows.get(own), Some(Row::TeamShares { folded: true, .. }));
        let mut list: Vec<_> =
            rows.into_iter().enumerate().map(|(i, row)| self.draw_row(i, row, i == place, strip, window, cx)).collect();
        let mut team = list.split_off(own).into_iter();
        // Above a panel in a low window there can be no room for so much as its heading.
        let has_room = self.shares_height(window) >= TEAM_HEADING;
        let team = team
            .next()
            .filter(|_| has_room)
            .map(|heading| self.draw_team_part(heading, team.collect(), folded, strip, window, cx));
        let label = t(cx, "cmd.open_project");
        let open = match strip {
            None => self.foot_row("open-project", "plus", label, cx),
            Some(_) => self.little_button("open-project", "plus", label, "".into(), 0, false, Strip::Icons, cx).h(u(FOOT_ROW)),
        };
        // It takes as many lines as it does in the column.
        let words = self.column_width(window) - 12.;
        let nothing = small(cx).px(u(8.)).py(u(4.)).child(wrap(t(cx, "tree.empty")));
        let nothing = nothing.when(strip.is_some(), |d| d.w(u(words)).opacity(0.));
        div()
            .id("tree")
            .role(Role::Tree)
            .aria_label(t(cx, "tree.name"))
            .track_focus(&self.tree_focus)
            // Keys bring it the keyboard; a press on its empty part takes it from no terminal.
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("workspaces")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.tree_scroll)
                    .px(u(if strip.is_some() { strip::SIDE } else { 6. }))
                    .pb(u(BELOW_ROWS))
                    .children(list)
                    .when(empty, |d| d.child(nothing))
                    .child(
                        open.mt(u(ABOVE_HEADING))
                            .text_color(c(t_.muted))
                            .on_click(cx.listener(|this, _, window, cx| this.run(Command::OpenProject, window, cx))),
                    )
                    .children(strip.is_none().then(|| self.draw_server_parts(cx)).into_iter().flatten()),
            )
            .children(team)
    }

    /// The right edge: pulled to make the column wider, twice pressed to have it as at first.
    /// `beside`: it is the edge of its side, and what shares that goes along.
    fn draw_edge(&self, beside: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let edge = div().id("column-edge").debug_selector(|| "column edge".into()).absolute().top_0().bottom_0();
        let edge = if self.list_at_right() { edge.left(px(-3.)) } else { edge.right(px(-3.)) };
        edge.w(px(7.)).occlude().cursor_col_resize().hover(|d| d.bg(c(theme(cx).accent).opacity(0.5))).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let line = if beside { Line::Side(this.settings.list_side) } else { Line::Column };
                if ev.click_count == 2 {
                    this.forget_size(&line, window, cx);
                } else {
                    this.hold_line(line, ev.position, cx);
                }
                window.prevent_default();
                cx.notify();
            }),
        )
    }

    /// What teammates share: below the workspaces, as high as its rows or as a person made it.
    fn draw_team_part(
        &self,
        heading: AnyElement,
        rows: Vec<AnyElement>,
        folded: bool,
        strip: Option<Strip>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let t_ = theme(cx);
        let can_pull = can_pull_shares(&self.column_needs(), self.list_room(window));
        let held = matches!(self.drag, Some(Grip::Shares(..)));
        let edge = div().id("shares-edge").debug_selector(|| "shares edge".into()).absolute().left_0().right_0().top(px(-3.));
        let edge = edge
            .h(px(7.))
            .occlude()
            .cursor_row_resize()
            .hover(|d| d.bg(c(t_.accent).opacity(0.5)))
            .when(held, |d| d.bg(c(t_.accent)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if ev.click_count == 2 {
                        this.settings.shares_height = None;
                        this.save_settings(cx);
                    } else {
                        let line = this.list_end(window) - this.shares_height(window);
                        let beside = f32::from(ev.position.y) / Self::scale(window) - line;
                        this.drag = Some(Grip::Shares(this.settings.shares_height, beside));
                    }
                    window.prevent_default();
                    cx.notify();
                }),
            );
        let list = div()
            .id("shares")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pb(u(BELOW_ROWS))
            .track_scroll(&self.team_scroll)
            .children(rows);
        let part = div().relative().flex_none().pt(u(4.)).flex().flex_col().border_t_1().border_color(c(t_.line));
        part.px(u(if strip.is_some() { strip::SIDE } else { 6. }))
            .when(!folded, |d| d.h(u(self.shares_height(window))))
            .child(heading)
            .when(!folded, |d| d.child(list))
            .when(!folded && strip.is_none() && can_pull, |d| d.child(edge))
    }

    fn draw_find(&self, width: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let keys = match self.settings.f1 {
            _ if MAC => Command::Commands.shortcut(),
            true => "F1".to_owned(),
            false => "Ctrl+Shift+P".to_owned(),
        };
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
            // In a narrow column the words need the room.
            .when(width >= USUAL_COLUMN, |d| d.child(small(cx).flex_none().child(keys)))
            .on_click(cx.listener(|this, _, window, cx| this.run(Command::Commands, window, cx)))
    }

    /// One bar for each terminal in the order of the list below, `most` at most.
    pub fn draw_weave(&self, most: usize, cx: &mut Context<Self>) -> Div {
        let bars: Vec<_> = tree::bars(&self.projects(), &self.terminals, &self.wanted(), most)
            .iter()
            .map(|t| (t.id.clone(), t.full_name(), t.mark))
            .collect();
        div().h(u(22.)).flex_none().flex().items_end().gap(u(4.)).children(bars.into_iter().map(|(id, name, mark)| {
            let word = mark.map(|m| t(cx, m.text())).unwrap_or_default();
            mac::keeps_press(div())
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

    fn draw_row(
        &self,
        index: usize,
        row: Row,
        chosen: bool,
        strip: Option<Strip>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t_ = theme(cx);
        let chosen = chosen && self.tree_focus.is_focused(window);
        // Not the place in the list: rows come and go.
        let id = SharedString::from(row.id());
        let high = u(row.height(self.settings.only_titles));
        match row {
            Row::Pinned => self.draw_pins_heading(chosen, strip, cx).h(high).into_any_element(),
            Row::Project { project, running, folded } => {
                let (key, path, menu_path) = (project.key.clone(), project.folder.clone(), project.folder.clone());
                let open = self.open.as_ref().is_some_and(|o| o.key == project.key);
                let (thing, taken_name) = (Thing::Project(project.key.clone()), project.name.clone());
                let clicked = thing.clone();
                let stored = self.look.workspaces.iter().any(|w| workspace_key(&w.path) == project.key);
                let is_this = |about: &About| matches!(about, About::RenameProject(path) if workspace_key(path) == project.key);
                let (in_strip, colour) = (strip.is_some(), c(if open { t_.text } else { t_.muted }));
                let said = format!("{}, {}", project.name, tf(cx, "tree.running", &[("n", &running.to_string())]));
                let row = div()
                    .id(id.clone())
                    .role(Role::TreeItem)
                    .aria_selected(open)
                    .relative()
                    .debug_selector(|| format!("workspace {}", project.name))
                    .aria_label(said.clone())
                    .aria_expanded(!folded)
                    .when(chosen, |d| d.aria_active_descendant())
                    .mt(u(ABOVE_HEADING))
                    .mb(u(BELOW_HEADING))
                    .h(high)
                    .px(u(8.))
                    .flex()
                    .items_center()
                    .gap(u(7.))
                    .rounded(u(4.))
                    .border_1()
                    .border_color(if chosen { c(t_.text) } else { gpui::transparent_black() })
                    .cursor_pointer()
                    .when(self.is_carried(&thing), |d| d.opacity(0.4))
                    .hover(|d| d.bg(c(t_.select)))
                    .when(open, |d| d.bg(c(t_.raised)).child(mark(cx)))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        if this.is_second_click(&clicked, ev) {
                            return this.rename_project_here(path.clone(), window, cx);
                        }
                        // In the strip a press on it opens the column.
                        if in_strip {
                            return;
                        }
                        this.round.end();
                        this.leave_list(cx);
                        this.open_project(path.clone(), window, cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev, _, _| this.press_name(&thing, &taken_name, stored, ev)),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.open_menu(this.project_menu(&menu_path), ev.position, window, cx);
                        }),
                    );
                if let Some(strip) = strip {
                    let picture = letters(&project.name).into_any_element();
                    return little_heading(row.text_color(colour), strip, picture, project.name.into(), said).into_any_element();
                }
                let name = self.draw_in_place(is_this, cx).unwrap_or_else(|| {
                    let weight = if open { FontWeight::BOLD } else { FontWeight::SEMIBOLD };
                    cut(project.name.clone()).flex_1().text_color(colour).font_weight(weight)
                });
                let arrow = icon(if folded { "right" } else { "down" }, 12., c(t_.muted));
                let arrow = div().id(format!("fold {id}")).child(arrow).on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.fold(&key, window, cx);
                }));
                let running = (running > 0).then(|| small(cx).flex_none().child(running.to_string()));
                row.child(arrow).child(name).children(running).into_any_element()
            }
            Row::Terminal(terminal) => self.draw_terminal_row(terminal, chosen, strip, cx).h(high).into_any_element(),
            Row::Ended(ended) => self.draw_ended_row(ended, chosen, strip, window, cx).h(high).into_any_element(),
            Row::TeamShares { count, folded } => {
                self.draw_team_group(count, folded, chosen, strip, cx).h(high).into_any_element()
            }
            Row::Theirs(share) => self.draw_team_share(&share, chosen, strip, cx).h(high).into_any_element(),
            Row::Group(group) => self.draw_all_work(id, group, chosen, strip, cx).h(high).into_any_element(),
            Row::Child(work) => self.draw_work_row((id, index), work, chosen, strip, cx).h(high).into_any_element(),
        }
    }

    fn draw_terminal_row(&self, terminal: Terminal, chosen: bool, strip: Option<Strip>, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let here = self.current().as_ref() == Some(&terminal.id);
        let open = self.open.as_ref().is_some_and(|o| o.key == terminal.project);
        let pressing = matches!(terminal.mark, Some(Mark::Waiting | Mark::Done));
        let name = terminal.full_name();
        let taken_name = name.clone();
        let titles = self.settings.only_titles;
        let rests = terminal.since.filter(|_| titles && !terminal.mark.is_some_and(Mark::works));
        // A quiet one has nothing to say but what works in it, and when it stopped where that is seen.
        let state = terminal.mark.or(rests.map(|_| Mark::Done));
        let mut second = state.map(|m| t(cx, m.text()).to_string()).unwrap_or_default();
        if let (Some(since), Some(_)) = (terminal.since, state) {
            second.push_str(&format!(" · {}", ago(since, now_ms(), cx)));
        }
        let place = place_beside(terminal.pinned_from.as_ref(), terminal.runs_in.as_deref());
        let place = place.or_else(|| (open && terminal.tab.is_none()).then(|| t(cx, "tree.no_tab")));
        let thing = self.row_thing(&terminal.id, terminal.tab);
        let (id, menu_for) = (terminal.id.clone(), terminal.id.clone());
        let agent = terminal.agent.clone();
        let state = state.is_some().then(|| second.clone());
        let eye = self.eye_of(&terminal.id);
        let shared = eye.as_ref().map(|eye| self.eye_words(eye, cx).to_string());
        let tab = place.as_ref().map(ToString::to_string);
        let starter = self.starter_words(terminal.starter.as_deref(), terminal.depth, cx).map(String::from);
        let said = [Some(name.clone()), state, agent.clone(), shared, tab, starter];
        let said = said.into_iter().flatten().collect::<Vec<_>>().join(", ");
        let row = tree_row(terminal.id.clone(), here, chosen, cx)
            .debug_selector(|| format!("row {}", terminal.id))
            .when(self.goes_along(&thing, &terminal.project, terminal.pinned_from.is_some()), |d| d.opacity(0.4))
            .aria_label(said.clone())
            .on_mouse_down(MouseButton::Left, self.takes_row(terminal.id.clone(), thing, taken_name, cx))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.open_terminal_menu(&menu_for, false, ev.position, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.choose(&id, window, cx)));
        let other = eye.map(|eye| self.draw_eye(&terminal.id, &eye, cx).into_any_element());
        if let Some(strip) = strip {
            // Among icons a quiet one has nothing in its corner.
            let state = (strip == Strip::Names || terminal.mark.is_some()).then(|| {
                let word = terminal.mark.map_or("quiet", Mark::text);
                sign(terminal.mark, CORNER, cx).debug_selector(|| format!("state {} {word}", terminal.id)).into_any_element()
            });
            let picture = badge(&terminal.id, agent.as_deref(), cx).into_any_element();
            let (depth, waits) = (terminal.depth, terminal.mark == Some(Mark::Waiting));
            let back = c(if here { t_.chosen } else { t_.base });
            return little_row(
                row,
                strip,
                Little { picture, state, other, name: name.into(), said, depth, waits, low: titles, back },
                cx,
            );
        }
        let place = if titles { rests.map(|since| ago(since, now_ms(), cx)) } else { place };
        row.pl(below(terminal.depth))
            .when(titles, |d| d.tooltip(tip(said)))
            .child(sign(terminal.mark, 14., cx))
            .child(badge(&terminal.id, agent.as_deref(), cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(cut(name).line_height(u(18.)).when(here || pressing, |d| d.font_weight(FontWeight::SEMIBOLD)))
                    .when_some(agent.filter(|_| !titles), |d, agent| {
                        d.child(
                            small(cx)
                                .when(here, |d| d.text_color(c(t_.text)))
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
            .children(other)
            .children(place.map(|place| beside(place, here, cx)))
    }

    /// Its last screen is still in its tab: dimmed, with what became of it in words.
    fn draw_ended_row(
        &self,
        ended: Ended,
        chosen: bool,
        strip: Option<Strip>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t_ = theme(cx);
        let here = self.current().as_ref() == Some(&ended.id);
        let failed = ended.code.filter(|code| *code != 0 && !ended.left);
        let (word, became, colour) = match failed {
            Some(code) => (tf(cx, "tree.failed", &[("code", &code.to_string())]), "failed", t_.danger),
            None if ended.left => (t(cx, "tree.left"), "left", t_.muted),
            None if ended.code == Some(0) => (t(cx, "tree.done"), "done", t_.muted),
            None => (t(cx, "tree.ended"), "ended", t_.muted),
        };
        let sign = match became {
            "failed" => "sign-failed",
            "done" => "sign-done",
            _ => "sign-quiet",
        };
        let since = self.ended_at(&ended, cx).filter(|_| !ended.left);
        let since = since.map(|since| ago(since, now_ms(), cx));
        let word = since.clone().map_or(word.clone(), |since| format!("{word} · {since}").into());
        let place = place_beside(ended.pinned_from.as_ref(), ended.runs_in.as_deref());
        let starter = self.starter_words(ended.starter.as_deref(), ended.depth, cx);
        let agent = ended.agent.clone();
        let said = [Some(ended.name.clone().into()), Some(word.clone()), agent.clone().map(Into::into), place.clone(), starter];
        let said = said.into_iter().flatten().collect::<Vec<_>>().join(", ");
        let (thing, taken_name) = (self.row_thing(&ended.id, ended.tab), ended.name.clone());
        let (id, menu_for, ended_for, chosen_id) = (ended.id.clone(), ended.id.clone(), ended.id.clone(), ended.id.clone());
        let (pointed, under) = (self.helpers.pointed.as_ref() == Some(&id), id.clone());
        // As in a tab: a screen reader finds it in every row. It lies over the end of the words.
        let close = (pointed || window.is_a11y_active()).then(|| {
            let (label, to_close) = (tf(cx, "tree.close", &[("name", &ended.name)]), id.clone());
            let close = icon_button("close-ended", "close", label, cx)
                .size(u(18.))
                .debug_selector(|| format!("close row {id}"))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    // The second click of two is on the row that came to this place.
                    if ev.click_count() != 2 {
                        this.close_ended(&to_close, window, cx);
                    }
                }));
            let over = div().absolute().right(u(4.)).top_0().bottom_0().pl(u(4.)).flex().items_center();
            over.bg(c(if here { t_.chosen } else { t_.select })).child(close).when(!pointed, |d| d.opacity(0.))
        });
        let row = tree_row(ended.id, here, chosen, cx)
            .debug_selector(|| format!("row {id}"))
            .aria_label(said.clone())
            .text_color(c(if here { t_.text } else { t_.muted }))
            .when(self.goes_along(&thing, &ended.project, ended.pinned_from.is_some()), |d| d.opacity(0.4))
            .on_mouse_down(MouseButton::Left, self.takes_row(ended_for, thing, taken_name, cx))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.open_terminal_menu(&menu_for, false, ev.position, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.choose(&chosen_id, window, cx)));
        let sign = |size: f32| icon(sign, size, c(colour)).debug_selector(|| format!("sign {id} {became}"));
        if let Some(strip) = strip {
            let (picture, state) = (badge(&id, agent.as_deref(), cx).into_any_element(), Some(sign(CORNER).into_any_element()));
            let back = c(if here { t_.chosen } else { t_.base });
            let (name, depth) = (ended.name.into(), ended.depth);
            return little_row(
                row,
                strip,
                Little { picture, state, other: None, name, said, depth, waits: false, low: self.settings.only_titles, back },
                cx,
            );
        }
        let titles = self.settings.only_titles;
        let place = if titles { since } else { place };
        row.pl(below(ended.depth))
            .when(titles, |d| d.tooltip(tip(said)))
            .child(sign(14.))
            .child(badge(&id, agent.as_deref(), cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(cut(ended.name).line_height(u(18.)).when(here, |d| d.font_weight(FontWeight::SEMIBOLD)))
                    .when(!titles, |d| {
                        d.child(
                            small(cx)
                                .when(failed.is_some(), |d| d.text_color(c(t_.danger)))
                                .when(here, |d| d.text_color(c(t_.text)))
                                .child(cut(word)),
                        )
                    }),
            )
            .children(place.map(|place| beside(place, here, cx)))
            .children(close)
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                if *over {
                    this.helpers.pointed = Some(under.clone());
                } else if this.helpers.pointed.as_ref() == Some(&under) {
                    this.helpers.pointed = None;
                }
                cx.notify();
            }))
    }

    /// Whose helper it is, where it stands below that one.
    fn starter_words(&self, starter: Option<&str>, depth: usize, cx: &gpui::App) -> Option<SharedString> {
        let name = starter.filter(|_| depth > 0).and_then(|id| self.shown_name(id))?;
        Some(tf(cx, "tree.started_by", &[("name", &name)]))
    }

    fn foot_row(&self, id: &'static str, picture: &'static str, label: SharedString, cx: &Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        div()
            .id(id)
            .debug_selector(|| format!("foot {id}"))
            .role(Role::Button)
            .aria_label(label.clone())
            .h(u(FOOT_ROW))
            .px(u(8.))
            .flex()
            .items_center()
            .gap(u(8.))
            .rounded(u(4.))
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .child(div().debug_selector(|| format!("foot picture {id}")).flex_none().child(icon(picture, 16., c(t_.muted))))
            .child(cut(label).flex_1())
    }

    /// Its rows, and the room around them.
    pub fn foot_height(&self) -> f32 {
        let connected = !matches!(self.look.link, None | Some(LinkState::Local));
        12. + FOOT_ROW * if connected { 3. } else { 2. }
    }

    pub fn draw_foot(&self, strip: Option<Strip>, cx: &mut Context<Self>) -> Div {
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
        // Something in the messages needs its person: whoever never opens them can notice it here.
        let asks = sealed::asks(&self.talks.lines);
        let row = |id, picture, label: SharedString, word: &str, count, cx: &Context<Self>| {
            let asks = asks && id == "team";
            let said = if asks { format!("{label}, {}", t(cx, "sealed.asks")).into() } else { label.clone() };
            match strip {
                None => {
                    let row = self.foot_row(id, picture, label, cx).aria_label(said);
                    row.children(asks.then(|| asks_sign("the team", 12., cx)))
                }
                Some(strip) => self.little_button(id, picture, said, t(cx, word), count, asks, strip, cx).h(u(FOOT_ROW)),
            }
        };
        div()
            .flex_none()
            .py(u(6.))
            .px(u(if strip.is_some() { strip::SIDE } else { 6. }))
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
                    row("questions", "question", label, "questions.title", waiting + answers, cx)
                        .when(waiting == 0 && answers > 0, |d| d.text_color(c(t_.accent)).font_weight(FontWeight::SEMIBOLD))
                        .when(waiting > 0, |d| d.text_color(c(t_.warning)).font_weight(FontWeight::SEMIBOLD))
                        .on_click(cx.listener(|this, _, window, cx| this.run(Command::Questions, window, cx))),
                )
            })
            .child(
                row("team", "people", self.team_label(t(cx, team), cx), "settings.team", self.unread_messages(), cx)
                    .when(self.unread_messages() > 0, |d| d.text_color(c(t_.accent)).font_weight(FontWeight::SEMIBOLD))
                    .when(trouble, |d| d.text_color(c(t_.warning)))
                    .on_click(cx.listener(|this, _, window, cx| this.open_team(None, window, cx))),
            )
            .child(
                row("settings", "settings", t(cx, "cmd.settings"), "cmd.settings", 0, cx)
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
        if ev.keystroke.modifiers.alt {
            return self.move_row(ev.keystroke.key.as_str(), rows.get(at), window, cx);
        }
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
            ("right", Some(Row::Group(Group { terminal, open: false, .. })))
            | ("left", Some(Row::Group(Group { terminal, open: true, .. })))
            | ("enter", Some(Row::Group(Group { terminal, .. }))) => self.turn_work(&terminal.clone(), window, cx),
            ("left", Some(row)) => {
                // From a piece of work to the row that stands for all of them, if there is one.
                let above = |r: &Row| match (r, row) {
                    (Row::Pinned | Row::Project { .. } | Row::TeamShares { .. }, _) => true,
                    (Row::Group(group), Row::Child(work)) => group.terminal == work.terminal,
                    _ => false,
                };
                let up = rows[..at].iter().rposition(above);
                self.put_tree_at(up.unwrap_or(0), &rows);
            }
            ("enter", Some(Row::Project { project, .. })) => {
                self.end_peek(window, cx);
                self.round.end();
                self.open_project(project.folder.clone(), window, cx);
            }
            ("enter", Some(Row::Pinned)) => {}
            ("enter", Some(Row::TeamShares { .. })) => self.fold(GROUP, window, cx),
            ("enter", Some(Row::Theirs(share))) => self.choose_team_share(&share.id.clone(), window, cx),
            ("enter", Some(Row::Child(work))) => self.look_into(work.clone(), window, cx),
            ("enter", Some(Row::Terminal(Terminal { id, .. }) | Row::Ended(Ended { id, .. }))) => {
                self.end_peek(window, cx);
                self.choose(&id.clone(), window, cx)
            }
            ("escape", _) => {
                self.end_peek(window, cx);
                self.focus_terminal(window, cx);
            }
            _ => return false,
        }
        // The team's heading is not scrolled.
        match rows.iter().position(|row| matches!(row, Row::TeamShares { .. })) {
            Some(heading) if self.tree_at > heading => self.team_scroll.scroll_to_item(self.tree_at - heading - 1),
            Some(heading) if self.tree_at == heading => {}
            _ => self.tree_scroll.scroll_to_item(self.tree_at),
        }
        cx.notify();
        true
    }

    /// With Alt: the row goes up or down, and with a terminal its tab.
    fn move_row(&mut self, key: &str, row: Option<&Row>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let side = match key {
            "up" => Side::Up,
            "down" => Side::Down,
            _ => return false,
        };
        match row {
            Some(Row::Project { project, .. }) => self.move_project(&project.folder, side, window, cx),
            Some(
                Row::Terminal(Terminal { id, pinned_from: Some(_), .. }) | Row::Ended(Ended { id, pinned_from: Some(_), .. }),
            ) => self.move_pin(&id.clone(), side, window, cx),
            Some(Row::Terminal(Terminal { tab: Some(tab), .. }) | Row::Ended(Ended { tab: Some(tab), .. })) => {
                if let Some(to) = self.beside_row(&self.tree_rows(), *tab, side) {
                    self.put_tab(*tab, to, window, cx);
                }
            }
            _ => {}
        }
        true
    }

    /// A row that is moved takes its tab with it. One that is pinned, or has no tab here, goes
    /// alone, and only to the pinned ones or away from them.
    fn row_thing(&self, id: &str, tab: Option<usize>) -> Thing {
        let spot = tab.filter(|_| !self.is_pinned(id)).and_then(|tab| self.spot_of_tab(tab));
        spot.map_or_else(|| Thing::Terminal(id.to_owned()), Thing::Row)
    }

    fn takes_row(
        &self,
        id: String,
        thing: Thing,
        name: String,
        cx: &Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, ev: &MouseDownEvent, _, _| {
            this.take_row(id.clone(), thing.clone(), name.clone(), ev.position);
        })
    }
}

/// Where the row of a terminal begins with so many starters above it.
pub fn below(depth: usize) -> Rems {
    u(20. + BELOW * depth.min(DEEPEST) as f32)
}

/// Its workspace among the pinned ones, where that is not above it; else the folder it runs in,
/// if that is another one.
fn place_beside(pinned_from: Option<&String>, runs_in: Option<&Path>) -> Option<SharedString> {
    let folder = || runs_in.map(folder_name);
    pinned_from.cloned().or_else(folder).map(SharedString::from)
}

/// What is said at the right end of a row. The name keeps the larger part.
fn beside(words: SharedString, here: bool, cx: &gpui::App) -> Div {
    small(cx).flex_none().max_w(gpui::relative(0.4)).when(here, |d| d.text_color(c(theme(cx).text))).child(cut(words))
}

/// At the left end of what is open or in front.
fn mark(cx: &gpui::App) -> Div {
    div().absolute().left_0().top(u(4.)).bottom(u(4.)).w(u(3.)).rounded(u(2.)).bg(c(theme(cx).accent))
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
        .pl(u(20.))
        .pr(u(8.))
        .flex()
        .items_center()
        .gap(u(8.))
        .rounded(u(4.))
        .border_1()
        .border_color(if chosen { c(t_.text) } else { gpui::transparent_black() })
        .cursor_pointer()
        .hover(|d| d.bg(c(if here { t_.chosen } else { t_.select })))
        .when(chosen, |d| d.aria_active_descendant())
        .when(here, |d| d.bg(c(t_.chosen)).child(mark(cx)))
}
