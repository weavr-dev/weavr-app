//! The whole window, drawn: title bar with tabs, panes with their headers, and what lies over
//! them. The terminals keep their size whatever is opened.

use gpui::{
    AnyElement, ClickEvent, Context, Div, ElementId, Entity, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Render, Role, ScrollHandle, SharedString, Stateful, Svg, Window, WindowControlArea, deferred, div, prelude::*,
    px,
};
use weavr_app_model::keymap::Command;
use weavr_app_model::live_code::LiveCode;
use weavr_app_model::mac::{MAC, bar_left, beside_strip};
use weavr_app_model::names::short_browser;
use weavr_app_model::panes;
use weavr_app_model::pinned;
use weavr_app_model::places::tabs_need;
use weavr_app_model::text::printable;
use weavr_app_model::watch::Mark;
use weavr_types::{Continues, PaneId, Rect, SplitDir, Tab};

use super::column::{BAR, BARS};
use super::dialogs::MENU_WIDTH;
use super::keyboard::Offer;
use super::keys::opens_links;
use super::mac;
use super::overlay::{Overlay, Page};
use super::palette::hints;
use super::parts::{Kind, button, cut, icon, icon_button, logo, said, sign, small, telling, telling_with, tip, wrap};
use super::peek::Peeked;
use super::questions_view::title_of;
use super::share_view::what_words;
use super::shell::{Service, Shell, TITLE_HEIGHT, at};
use super::sides::placed;
use super::stops::{Stops, into_sight, stop};
use super::style::{Style, TITLE_FONT, c, t, tf, theme, u, ui_font};
use super::terminal::TerminalView;
use super::work_view::FROM_TOP;
use crate::link::{End, Trouble};

/// How wide the questions are, at the right side of the window.
pub const QUESTIONS: f32 = 420.;
/// The widest message.
const MESSAGE: f32 = 460.;
const HEADER: f32 = 32.;
/// The width of one of the window's own buttons, and what is always left to move it by.
const CONTROL: f32 = 46.;
/// All of them. macOS draws its own.
const CONTROLS: f32 = if MAC { 0. } else { 3. * CONTROL };
const DRAG: f32 = 24.;
/// Before the first button of the title bar.
const LEFT: f32 = 12.;
/// The button for a new terminal, and the one that shows the column.
const NEW: f32 = 38.;
const SHOW: f32 = 46.;
/// Tabs in less than this say nothing.
const LEAST_ROOM: f32 = 60.;
/// The sign of a connected browser: its icon, what is between its parts, the inside of its button
/// on both sides, and the most a browser's name gets.
const MARKER_ICON: f32 = 14.;
const MARKER_GAP: f32 = 8.;
const MARKER_BUTTON: f32 = 10.;
const BROWSER: f32 = 120.;

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.keep_readme(window, cx);
        self.stand_back();
        self.star_stands_back();
        if self.has_count_band() {
            self.measure_count(window, cx);
        }
        self.note_what_is_shown();
        self.forget_lost_choice();
        self.mind_order();
        self.covers.borrow_mut().clear();
        self.watch_finished(window, cx);
        self.mind_peek(window, cx);
        self.mind_messages(window, cx);
        self.mind_line(window);
        self.mind_carry(window, cx);
        self.tell_sizes_held(cx);
        let t_ = theme(cx);
        let list = self.column_room(window);
        let column = self.column_beside(window).then(|| placed(list).child(self.draw_column(window, cx)));
        let (peeks, covers) = (self.peeks_at(&Peeked::Column), self.column_covers(window));
        // While the column lies there it covers its strip, which has nothing to show then.
        let strip = self.strip(window).filter(|_| !covers);
        let strip = strip.map(|strip| placed(list).child(self.draw_strip(strip, window, cx)));
        let over = covers.then(|| {
            let column = self.draw_column(window, cx);
            let away = cx.listener(|this: &mut Shell, _: &MouseDownEvent, _, cx| {
                this.column_over = false;
                cx.notify();
            });
            let place = placed(list).occlude().child(column);
            let place = deferred(if peeks { place.shadow_lg() } else { place.on_mouse_down_out(away) });
            // The questions and the messages open from the right, and it widens over them there.
            let beside = matches!(self.overlay, Some(Overlay::Questions(_) | Overlay::Team));
            place.with_priority(if beside && self.list_at_right() { 2 } else { 0 })
        });
        let bar = self.draw_bar(window, cx);
        let band = self.draw_band(window, cx);
        self.tell_mods(cx);
        let main = self.draw_main(window, cx);
        let left = self.dock(window).1;
        let main = placed(left).overflow_hidden().child(main);
        let head = placed(self.sides(window).rooms.head).flex().flex_col().child(bar).children(band);
        let panels = self.draw_docked(window, cx);
        let talk = self.draw_talk_beside(window, cx);
        let between = self.draw_between(window, cx);
        // Over a window that is open: what it did is said there.
        let messages =
            self.draw_messages(window, cx).map(|d| deferred(d).with_priority(if self.overlay.is_some() { 2 } else { 0 }));
        // The line somebody was at may be gone.
        self.settle_peek(window, cx);
        let below = self.draw_below_menu(window, cx).map(|d| deferred(d).with_priority(1));
        let overlay = self.draw_overlay(window, cx).map(|d| deferred(d).with_priority(1));
        let choosing = self.draw_choosing(window, cx);
        let visits = self.draw_visits(window, cx);
        let carried = self.draw_carried(window, cx);
        div()
            .id("window")
            .role(Role::Group)
            .size_full()
            .flex()
            .bg(c(t_.base))
            .text_color(c(t_.text))
            .font(ui_font(FontWeight::NORMAL))
            .text_size(u(13.))
            .line_height(u(18.))
            .track_focus(&self.focus)
            // The window itself can have the keyboard, but a press on an empty place does not give it:
            // moving the window by its title must not take the keyboard from a terminal.
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .capture_any_mouse_down(cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                this.touch();
                if ev.click_count == 1 {
                    this.clicked = None;
                }
                if ev.button == MouseButton::Left && this.talks.picked.take().is_some() {
                    cx.notify();
                }
            }))
            .capture_key_down(cx.listener(Self::on_key))
            .on_modifiers_changed(cx.listener(|this, ev: &gpui::ModifiersChangedEvent, window, cx| {
                let ctrl = opens_links(&ev.modifiers) && this.overlay.is_none();
                for (view, _) in this.views.values() {
                    view.update(cx, |view, cx| view.look_over(window.mouse_position(), ctrl, cx));
                }
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                if ev.pressed_button.is_some() {
                    this.touch();
                }
                this.pull(ev, window, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseUpEvent, window, cx| {
                    this.put_down(ev.position, window, cx);
                }),
            )
            .child(self.follow_pointer(cx))
            .children(column)
            .children(strip)
            .child(head)
            .child(main)
            .children(talk)
            .children(panels)
            .children(between)
            .children(self.draw_changes_file(window, cx))
            .children(self.draw_changes_list(window, cx))
            .children(over)
            .children(messages)
            .children(below)
            .children(overlay)
            .children(choosing)
            .children(visits)
            .children(carried)
    }
}

/// The height of a row in a list.
const FOLDER_HEIGHT: f32 = 32.;

/// The parts of the title bar that depend on its width.
struct Bar {
    /// So many bars of the weave.
    bars: usize,
    /// For all tabs together.
    tabs: f32,
}

/// The sign of a connected browser. It is measured, for the tabs get what it leaves.
struct Marker {
    /// The browser in a word or two; `None` where there is no room for one.
    name: Option<(SharedString, f32)>,
    /// All of it, for the pointer and a screen reader.
    whole: SharedString,
    button: SharedString,
    width: f32,
}

pub struct FirstPage {
    above: f32,
    with_logo: bool,
    /// How many of the folders found have room.
    pub folders: usize,
}

impl Shell {
    // ---- title bar ----

    fn draw_bar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        // While a teammate is there their sign says it all: its menu has the own browser too.
        let guests = self.sign_in_bar(window, cx);
        let marker = if guests.is_none() { self.browser_marker(window, cx) } else { None };
        let signs = guests.as_ref().map(|sign| sign.width).or(marker.as_ref().map(|marker| marker.width));
        let Bar { bars, tabs } = self.bar_parts(signs.unwrap_or(0.), window);
        // The glance at everything goes on without the column.
        let nothing = !self.list_is_seen(window);
        let show = nothing.then(|| {
            let show = mac::keeps_press(icon_button("show-column", "column", t(cx, "cmd.toggle_column"), cx))
                .debug_selector(|| "show column".into())
                .on_click(cx.listener(|this, _, window, cx| this.run(Command::ToggleColumn, window, cx)));
            mac::moves_window(div())
                .flex_none()
                .pl(u(bar_left(MAC, window.is_fullscreen(), LEFT)))
                .flex()
                .items_center()
                .child(show)
        });
        let weave = nothing.then(|| {
            let left = mac::moves_window(div()).flex_none().px(u(4.)).flex().items_center();
            left.when(bars > 0, |d| d.child(self.draw_weave(bars, cx)))
        });
        // Behind the last tab, where the new one comes; with many tabs it stays at the end of their room.
        let settings = matches!(self.over_the_terminals(), Some(Overlay::Settings(_)));
        let back = settings.then(|| self.draw_settings_back(tabs - DRAG, window, cx));
        let new = (self.open.is_some() && !settings).then(|| {
            div()
                .id("new")
                .debug_selector(|| "new tab".into())
                .role(Role::Button)
                .aria_label(t(cx, "cmd.new_terminal"))
                .flex_none()
                .w(u(NEW))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|d| d.bg(c(t_.select)))
                .tooltip(tip(t(cx, "tab.new")))
                .child(icon("plus", 14., c(t_.muted)))
                .on_click(cx.listener(|this, _, window, cx| this.run(Command::NewTerminal, window, cx)))
        });
        let maximise = if window.is_maximized() { "win-restore" } else { "win-max" };
        let controls = (!MAC).then(|| {
            [
                control("minimise", "win-min", WindowControlArea::Min, "window.minimise", cx),
                control("maximise", maximise, WindowControlArea::Max, "window.maximise", cx),
                control("close-window", "win-close", WindowControlArea::Close, "window.close", cx),
            ]
        });
        div()
            .h(u(TITLE_HEIGHT))
            .flex_none()
            .flex()
            .items_stretch()
            .relative()
            .bg(c(t_.base))
            // Under the tabs: the one in front covers it.
            .child(div().absolute().left_0().right_0().bottom_0().h(px(1.)).bg(c(t_.border)))
            // What has no room is cut off here: nothing moves the window's own buttons.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_stretch()
                    .overflow_hidden()
                    .pl(u(self.beside_strip(window)))
                    .children(show)
                    .children(weave)
                    .children(back)
                    .children((tabs >= LEAST_ROOM && !settings).then(|| self.draw_tabs(tabs, window, cx)).flatten())
                    .children(new)
                    .child(mac::moves_window(div()).flex_1().min_w(u(DRAG)).window_control_area(WindowControlArea::Drag)),
            )
            .children((self.has_changes_button(window) && !settings).then(|| self.draw_changes_button(cx)))
            .children(marker.map(|marker| self.draw_browser_marker(marker, cx)))
            .children(guests.map(|sign| self.draw_sign(sign, cx)))
            .children(controls.into_iter().flatten())
    }

    /// Where the title bar is narrow the tabs and the signs need all of it; the command list still
    /// opens what has changed.
    fn has_changes_button(&self, window: &Window) -> bool {
        self.open.is_some() && !self.is_tight(window)
    }

    /// At the right end of the title bar: what has changed.
    fn draw_changes_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        mac::keeps_press(div().id("changes"))
            .debug_selector(|| "changes button".into())
            .role(Role::Button)
            .aria_label(t(cx, "cmd.changes"))
            .flex_none()
            .w(u(NEW))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .when(self.changes.is_some(), |d| d.bg(c(t_.select)))
            .tooltip(tip(t(cx, "changes.title")))
            .child(icon("branch", 15., if self.changes.is_some() { c(t_.accent) } else { c(t_.muted) }))
            .on_click(cx.listener(|this, _, window, cx| this.run(Command::Changes, window, cx)))
    }

    /// What fits into the title bar. The window's own buttons always do, and the name of the tab in
    /// front unless a teammate is there; the weave and the words give way first.
    fn bar_parts(&self, signs: f32, window: &Window) -> Bar {
        let room = self.bar_room(window) - signs;
        let bars = if self.list_is_seen(window) {
            0.
        } else {
            ((room - 10. - self.room_for_tabs()) / BAR).clamp(0., BARS as f32).floor()
        };
        let tabs = room - bars * BAR;
        // Only for the sign of a teammate do they give way altogether.
        Bar { bars: bars as usize, tabs: if self.guests().is_empty() { tabs.max(LEAST_ROOM) } else { tabs } }
    }

    /// What the title bar has for tabs, the weave and signs.
    fn bar_room(&self, window: &Window) -> f32 {
        let new = if self.open.is_some() { NEW } else { 0. };
        let show = match self.list_is_seen(window) {
            false => SHOW - LEFT + bar_left(MAC, window.is_fullscreen(), LEFT),
            true => self.beside_strip(window),
        };
        let changes = if self.has_changes_button(window) { NEW } else { 0. };
        self.main_width(window) - self.beside_controls() - DRAG - new - changes - show
    }

    /// On a Mac the window's own buttons are wider than a strip, and all of them are in the title
    /// bar where the list is at the right.
    fn beside_strip(&self, window: &Window) -> f32 {
        match self.list_is_seen(window) {
            false => 0.,
            true => beside_strip(MAC, window.is_fullscreen(), self.side_width(window)),
        }
    }

    fn room_for_tabs(&self) -> f32 {
        let (pinned, count) = self.open.as_ref().map_or((0, 0), |o| (pinned::count(&o.layout), o.layout.tabs.len()));
        tabs_need(pinned, count)
    }

    /// The window's own buttons, at its right end.
    pub fn beside_controls(&self) -> f32 {
        CONTROLS
    }

    /// The sign of the teammates who are there.
    pub fn sign_in_bar(&self, window: &Window, cx: &gpui::App) -> Option<super::guests::Sign> {
        let room = self.bar_room(window);
        self.sign_of_guests(room - self.room_for_tabs(), room, window, cx)
    }

    /// While a browser is connected, that is always on the screen and one action ends it.
    fn browser_marker(&self, window: &Window, cx: &gpui::App) -> Option<Marker> {
        let connected = &self.remote()?.connected;
        let first = printable(&connected.first()?.label);
        let short = short_browser(&first).to_owned();
        let (whole, name) = match connected.len() - 1 {
            0 => (tf(cx, "remote.marker", &[("name", &first)]), short),
            n => (tf(cx, "remote.marker_more", &[("name", &first), ("n", &n.to_string())]), format!("{short} +{n}")),
        };
        let tight = self.is_tight(window);
        let button = t(cx, if tight { "remote.cut_off" } else { "remote.cut_off_browser" });
        let wide = |text: &str| Self::text_width(text, FontWeight::SEMIBOLD, window).ceil();
        let name = (!tight).then(|| (SharedString::from(name.clone()), wide(&name).min(BROWSER)));
        let words = name.as_ref().map_or(0., |(_, width)| width + MARKER_GAP);
        // The icon, the words, the button with its inside and edges, and the room on both sides.
        let width = MARKER_ICON + words + MARKER_GAP + wide(&button) + 2. * MARKER_BUTTON + 2. + 2. * MARKER_GAP;
        Some(Marker { name, whole, button, width })
    }

    fn draw_browser_marker(&self, marker: Marker, cx: &mut Context<Self>) -> Stateful<Div> {
        let danger = c(theme(cx).danger);
        let Marker { name, whole, button: label, width } = marker;
        let cut_off = button("cut-off", label, Kind::Danger, cx)
            .h(u(24.))
            .px(u(MARKER_BUTTON))
            .on_click(cx.listener(|this, _, window, cx| this.cut_browsers(window, cx)));
        let name = name.map(|(name, width)| cut(name).flex_none().w(u(width)));
        let marker = div().id("browser-marker").flex_none().w(u(width)).px(u(MARKER_GAP)).flex().items_center();
        let marker = marker.gap(u(MARKER_GAP)).text_color(danger).font_weight(FontWeight::SEMIBOLD);
        let marker = marker.debug_selector(|| "browser marker".into()).tooltip(tip(whole.clone()));
        said(marker, whole).child(icon("browser", MARKER_ICON, danger)).children(name).child(cut_off)
    }

    // ---- the service ----

    fn draw_band(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t_ = theme(cx);
        self.open.as_ref()?;
        let Service::Down(trouble, since) = &self.service else {
            if self.has_differ_band() {
                return Some(self.draw_differ_band(window, cx));
            }
            let new = self.has_new_app().then(|| self.draw_new_app(window, cx)).flatten();
            let go_on = || self.offers().then(|| self.draw_offer(window, cx));
            let teach = new.or_else(go_on).or_else(|| self.draw_teaching(window, cx));
            let count = teach.or_else(|| self.has_count_band().then(|| self.draw_count_band(window, cx)));
            return count.or_else(|| self.has_star_band().then(|| self.draw_star_band(window, cx)));
        };
        let old = match since.map_or(0, |s| s.elapsed().as_secs() / 60) {
            0 => t(cx, "service.just_now"),
            n => tf(cx, "service.old", &[("n", &n.to_string())]),
        };
        let words = div()
            .child(cut(trouble_words(trouble, cx).0).font_weight(FontWeight::SEMIBOLD))
            .child(cut(old).text_color(c(t_.muted)));
        let again =
            button("try", t(cx, "service.try_now"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| this.try_again(cx)));
        let sign = icon("sign-waiting", 18., c(t_.danger));
        let title = trouble_words(trouble, cx).0;
        Some(self.band(t_.danger, sign, title, words, vec![again.into_any_element()], window, cx))
    }

    /// A line over the terminals: what it says, and its buttons, below it where that is narrow.
    #[allow(clippy::too_many_arguments)]
    pub fn band(
        &self,
        edge: u32,
        sign: Svg,
        title: SharedString,
        words: Div,
        buttons: Vec<AnyElement>,
        window: &Window,
        cx: &gpui::App,
    ) -> Stateful<Div> {
        let tight = self.is_tight(window);
        let row = || div().flex().items_center().gap(u(12.));
        let says = row().min_w_0().when(!tight, |d| d.flex_1()).child(sign).child(words.flex_1().min_w_0());
        let band = telling(div().id("band"), title)
            .debug_selector(|| "band".into())
            .h(u(self.band_height(window)))
            .flex_none()
            .px(u(16.))
            .flex()
            .bg(c(theme(cx).raised));
        band.border_b_2()
            .border_color(c(edge))
            .map(|d| if tight { d.flex_col().justify_center().gap(u(8.)) } else { d.items_center().gap(u(12.)) })
            .child(says)
            .child(row().flex_none().justify_end().children(buttons))
    }

    // ---- the main area ----

    fn draw_main(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.open.is_some() {
            return self.draw_panes(window, cx);
        }
        let muted = c(theme(cx).muted);
        // The page of the first run keeps its place while folders are found below its field.
        let first = matches!((&self.service, &self.first), (Service::Up, Some(_)));
        let FirstPage { above, with_logo, .. } = Self::first_page(window);
        let inner = match (&self.service, &self.first) {
            (Service::Down(trouble, _), _) => {
                let (title, what) = trouble_words(trouble, cx);
                let again = button("again", t(cx, "service.try_again"), Kind::Main, cx)
                    .on_click(cx.listener(|this, _, _, cx| this.try_again(cx)));
                div()
                    .w(u(460.))
                    .max_w_full()
                    .child(icon("sign-waiting", 32., c(theme(cx).danger)))
                    .child(headline(title).mt(u(16.)).mb(u(6.)))
                    .child(div().text_size(u(14.)).line_height(u(21.)).mb(u(20.)).child(what))
                    .child(div().flex().child(again))
            }
            (Service::Up, Some(first)) => {
                let open = button("open", t(cx, "button.open"), Kind::Main, cx)
                    .on_click(cx.listener(|this, _, window, cx| this.finish_dialog(window, cx)));
                div()
                    .w(u(460.))
                    .max_w_full()
                    .children(with_logo.then(|| logo(112., cx).mb(u(22.))))
                    .child(headline(t(cx, "first.title")).mb(u(6.)))
                    .child(
                        div().text_size(u(14.)).line_height(u(21.)).mb(u(20.)).text_color(muted).child(wrap(t(cx, "first.what"))),
                    )
                    .child(self.draw_field(first, cx))
                    .child(div().mt(u(12.)).flex().child(open))
                    .child(small(cx).mt(u(20.)).child(wrap(t(cx, "first.no_account"))))
            }
            _ => div().text_color(muted).child(wrap(t(cx, "service.starting"))),
        };
        let page = div().size_full().bg(c(theme(cx).screen)).flex().justify_center();
        match first {
            true => page.items_start().pt(u(above)).child(inner),
            false => page.items_center().child(inner),
        }
    }

    /// How the page of the first run uses the height there is.
    pub fn first_page(window: &Window) -> FirstPage {
        let height = Self::height(window) - TITLE_HEIGHT;
        let with_logo = height >= 600.;
        // Everything but the folders, with a line that says what is wrong.
        let rest = if with_logo { 390. } else { 305. };
        let above = ((height - 380.) / 2.).min(height - rest - 5. * FOLDER_HEIGHT).max(16.);
        FirstPage { above, with_logo, folders: ((height - above - rest) / FOLDER_HEIGHT).max(1.) as usize }
    }

    fn draw_panes(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(tab) = self.open.as_ref().and_then(|o| o.layout.active()) else {
            return div().size_full().bg(c(theme(cx).screen)).child(self.draw_empty(None, true, window, cx));
        };
        let lines = if self.alone.is_none() { panes::borders(tab, self.panes_area(window)) } else { Vec::new() };
        let front = self.draw_places(tab, self.places(window), lines, Some(tab.focus), window, cx);
        // It lies over the one in front, which stays there with the keyboard and all its sizes.
        let looked_at = self.tab_in_view().and_then(|at| self.open.as_ref()?.layout.tabs.get(at)).map(|tab| {
            let area = self.panes_area(window);
            let panes = self.draw_places(tab, panes::places(tab, area), panes::borders(tab, area), None, window, cx);
            div().id("looked at").absolute().inset_0().occlude().bg(c(theme(cx).base)).child(panes)
        });
        front.children(looked_at)
    }

    /// The panes of a tab and the lines between them.
    fn draw_places(
        &self,
        tab: &Tab,
        places: Vec<(PaneId, Rect)>,
        lines: Vec<(SplitDir, Rect)>,
        focus: Option<PaneId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut out = div().size_full().relative();
        for (pane, rect) in places {
            let id = tab.root.leaf(pane).flatten().map(ToString::to_string);
            out = out.child(self.draw_pane(pane, rect, id, focus == Some(pane), window, cx));
        }
        for (i, (dir, line)) in lines.into_iter().enumerate() {
            out = out.child(self.draw_border(i, dir, line, cx));
        }
        out
    }

    /// A line of one pixel, with more room to take hold of it.
    fn draw_border(&self, i: usize, dir: SplitDir, line: Rect, cx: &mut Context<Self>) -> Stateful<Div> {
        let place = at(line);
        let grip = div().id(("border", i)).absolute().occlude().flex().items_center().justify_center();
        let (grip, thin) = match dir {
            SplitDir::SideBySide => (
                grip.left(place.left() - px(3.)).top(place.top()).w(px(7.)).h(place.size.height).cursor_col_resize(),
                div().w(px(1.)).h_full(),
            ),
            SplitDir::Stacked => (
                grip.left(place.left()).top(place.top() - px(3.)).h(px(7.)).w(place.size.width).cursor_row_resize(),
                div().h(px(1.)).w_full(),
            ),
        };
        grip.child(thin.bg(c(theme(cx).line))).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                if let Some(line) = this.border_at(i) {
                    this.hold_line(line, ev.position, cx);
                }
                cx.stop_propagation();
            }),
        )
    }

    fn draw_pane(
        &self,
        pane: PaneId,
        rect: Rect,
        id: Option<String>,
        focused: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t_ = theme(cx);
        let place = at(rect).inset(px(self.gap() / 2.));
        // The id keeps apart what has the same name in two panes.
        let frame = div()
            .id(("pane", pane.0 as usize))
            .absolute()
            .left(place.left())
            .top(place.top())
            .w(place.size.width)
            .h(place.size.height)
            .flex()
            .flex_col()
            .rounded(u(cx.global::<Style>().radius))
            .bg(c(t_.screen))
            .when(self.is_carried_pane(pane), |d| d.opacity(0.4));
        if let Some(inside) = id.as_ref().and_then(|id| self.draw_chat(id, window, cx)) {
            let id = id.unwrap_or_default();
            let press = cx.listener(move |this, _: &MouseDownEvent, window, cx| this.focus_pane(pane, window, cx));
            let inside = div().flex_1().min_h_0().relative().on_mouse_down(MouseButton::Left, press).child(inside);
            return frame.child(self.draw_header(&id, pane, focused, cx)).child(inside);
        }
        let view = id.as_ref().and_then(|id| self.views.get(id)).map(|(view, _)| view.clone());
        if let (Some(id), None, true) = (&id, &view, self.carries_panes()) {
            // It is attached as soon as nothing is carried any more.
            return frame.child(self.draw_header(id, pane, focused, cx));
        }
        let (Some(id), Some(view)) = (id, view) else {
            // The keyboard goes where the mouse was pressed; only that list shows a chosen row.
            let press = cx.listener(move |this, _: &MouseDownEvent, window, cx| this.focus_pane(pane, window, cx));
            return frame.on_mouse_down(MouseButton::Left, press).child(self.draw_empty(Some(pane), focused, window, cx));
        };
        let end = view.read(cx).end().filter(|_| matches!(self.service, Service::Up));
        let scrolled = view.read(cx).scrolled();
        let above = (scrolled > 0).then(|| draw_way_back(pane, scrolled, &view, cx));
        let find = self.draw_find_bar(&id, &view, cx);
        // Beside the bar with which one goes through the history, as the words below.
        let find = find.map(|bar| div().absolute().top(u(8.)).left(u(8.)).right(u(12.)).flex().justify_end().child(bar));
        // The service has last screens only in its memory, on purpose: they can hold private things.
        let gone = matches!(end, Some(End::Exited(_))) && view.read(cx).lost();
        let gone = gone.then(|| t(cx, "pane.no_screen"));
        let ended = end.map(|end| self.draw_ended(&id, pane, end, focused, gone.clone(), cx));
        let gone = gone.map(|text| {
            let place = div().absolute().inset_0().p(u(16.)).overflow_hidden().flex().items_center().justify_center();
            place.child(small(cx).min_w_0().text_center().child(wrap(text)))
        });
        frame
            .child(self.draw_header(&id, pane, focused, cx))
            .child(div().flex_1().min_h_0().relative().child(view).children(gone).children(above).children(find))
            .children(ended)
    }

    /// Under the last screen of a program: how it ended, and what can be done now.
    fn draw_ended(
        &self,
        id: &str,
        pane: PaneId,
        end: End,
        focused: bool,
        gone: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t_ = theme(cx);
        let left = self.known.get(id).is_some_and(|s| s.left);
        let (text, again) = match end {
            End::Exited(code) => {
                let text = match code {
                    Some(code) => tf(cx, "pane.ended_code", &[("code", &code.to_string())]),
                    None if left => t(cx, "pane.left"),
                    None => t(cx, "pane.ended"),
                };
                (text, self.can_start_again(id).then_some("pane.start_again"))
            }
            End::CutOff => (t(cx, "pane.cut_off"), Some("pane.look_again")),
        };
        let goes_on = self.goes_on(id).filter(|_| end != End::CutOff);
        let goes_on = goes_on.map(|how| if how == Continues::Choose { "pane.continue_choose" } else { "pane.continue" });
        // Enter is the first button.
        let enter = goes_on.or(again).filter(|_| focused).map(|key| tf(cx, "pane.enter_too", &[("what", &t(cx, key))]));
        let two_ways = (goes_on.is_some() && again.is_some()).then(|| t(cx, "pane.two_ways"));
        let goes_on = goes_on.map(|key| {
            let id = id.to_owned();
            button(("continue", pane.0 as usize), t(cx, key), Kind::Plain, cx).h(u(26.)).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.focus_pane(pane, window, cx);
                    this.start_over(&id, true, true, window, cx);
                },
            ))
        });
        let spoken =
            [Some(text.clone()), gone, two_ways.clone(), enter.clone()].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let words = div().flex_1().min_w(u(130.)).child(wrap(text));
        let words = words.children(enter.map(|text| small(cx).child(wrap(text))));
        let again = again.map(|key| {
            let id = id.to_owned();
            button(("again", pane.0 as usize), t(cx, key), Kind::Plain, cx).h(u(26.)).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.focus_pane(pane, window, cx);
                    match end {
                        End::Exited(_) => this.start_over(&id, false, true, window, cx),
                        End::CutOff => this.start_again(&id, window, cx),
                    }
                },
            ))
        });
        let close = button(("close-ended", pane.0 as usize), t(cx, "button.close"), Kind::Plain, cx).h(u(26.));
        let close = close.on_click(cx.listener(move |this, _, window, cx| {
            this.focus_pane(pane, window, cx);
            this.run(Command::ClosePane, window, cx);
        }));
        let bar =
            telling(div().id("ended"), spoken).flex_none().px(u(12.)).py(u(7.)).flex().flex_wrap().items_center().gap(u(8.));
        bar.bg(c(t_.raised))
            .border_t_1()
            .border_color(c(t_.border))
            .child(words)
            .child(div().flex().flex_wrap().gap(u(8.)).children(goes_on).children(again).child(close))
            .children(two_ways.map(|text| small(cx).w_full().child(wrap(text))))
    }

    fn draw_header(&self, id: &str, pane: PaneId, focused: bool, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let terminal = self.terminal(id).cloned();
        let mark = terminal.as_ref().and_then(|t| t.mark);
        let waiting = mark == Some(Mark::Waiting);
        let name = self.full_name(id).unwrap_or_default();
        let header_of = id.to_owned();
        let (agent, about) = terminal.map_or((None, None), |t| (t.agent, t.about));
        let rest = [agent, about].into_iter().flatten().collect::<Vec<_>>().join(" — ");
        let edge = match (waiting, focused) {
            (true, _) => t_.warning,
            (_, true) => t_.accent,
            _ => t_.line,
        };
        let stage = mark.map(|mark| {
            div().flex_none().text_color(c(if waiting { t_.warning } else { t_.muted })).child(wrap(t(cx, mark.text())))
        });
        let mut tools: Vec<AnyElement> = Vec::new();
        if self.alone.is_some() {
            let alone = small(cx).id("not-alone").min_w_0().cursor_pointer().child(cut(t(cx, "pane.alone")));
            tools
                .push(alone.on_click(cx.listener(|this, _, window, cx| this.run(Command::Alone, window, cx))).into_any_element());
        }
        tools.extend(self.draw_no_history(id, cx).map(IntoElement::into_any_element));
        tools.extend(self.draw_picture_sign(id, cx).map(IntoElement::into_any_element));
        // C-2: at the same place in both, so the way back is where the way there was.
        tools.extend(self.offers_view(id).then(|| self.draw_view_switch("head-view", id, cx).into_any_element()));
        // Always on the screen while teammates may reach it.
        tools.extend(self.eye_of(id).map(|eye| self.draw_eye_with_words(id, &eye, cx).into_any_element()));
        if focused {
            if let Some(home) = self.round.home().and_then(|home| self.shown_name(home)) {
                let back = button("back", tf(cx, "pane.back_to", &[("name", &home)]), Kind::Plain, cx).h(u(22.)).px(u(8.));
                tools.push(back.on_click(cx.listener(|this, _, window, cx| this.go_home(window, cx))).into_any_element());
            }
            let menu_for = id.to_owned();
            let split = icon_button("split", "split", t(cx, "cmd.split_right"), cx)
                .on_click(cx.listener(|this, _, window, cx| this.run(Command::SplitRight, window, cx)));
            let menu = icon_button("more", "menu", t(cx, "pane.menu"), cx).on_click(cx.listener(
                move |this, ev: &ClickEvent, window, cx| this.open_terminal_menu(&menu_for, true, ev.position(), window, cx),
            ));
            let to_close = id.to_owned();
            let close = icon_button(("close-pane", pane.0 as usize), "close", t(cx, "cmd.close_pane"), cx);
            let close = close.on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                // The second click of two is on the pane that came to this place.
                if ev.click_count() != 2 {
                    this.close_pane_of(&to_close, window, cx);
                }
            }));
            tools.extend([split, menu, close].map(IntoElement::into_any_element));
        }
        div()
            .debug_selector(|| format!("header {id}"))
            .h(u(HEADER))
            .flex_none()
            .pl(u(12.))
            .pr(u(6.))
            .flex()
            .items_center()
            .gap(u(8.))
            // As the tab in front, which goes on in it.
            .bg(c(t_.screen))
            .rounded_t(u(cx.global::<Style>().radius))
            .border_color(c(edge))
            .map(|d| if waiting { d.border_b_2() } else { d.border_b_1() })
            .text_color(c(if focused { t_.text } else { t_.muted }))
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.focus_pane(pane, window, cx);
                    this.press_header(pane, ev, cx);
                    let before = this.pressed.replace(pane);
                    if ev.click_count == 2 && before == Some(pane) {
                        this.run(Command::Alone, window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.open_terminal_menu(&header_of, true, ev.position, window, cx);
                }),
            )
            // It has what the tools leave: that others reach the terminal is always on the screen.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap(u(8.))
                    .child(sign(mark, 14., cx))
                    .child(cut(name).max_w(u(260.)).font_weight(FontWeight::SEMIBOLD))
                    .children(stage)
                    .child(cut(rest).flex_1().text_color(c(t_.muted))),
            )
            .child(
                // Two clicks on a button are not two on the header.
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(u(8.))
                    .children(tools)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            )
    }

    /// A place without a terminal: what can be started, and what runs without a place.
    /// It begins at its title where it is higher than its place, and is scrolled.
    fn draw_empty(&self, pane: Option<PaneId>, focused: bool, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let choices = self.startable();
        let id = ("empty", pane.map_or(0, |pane| pane.0 as usize));
        // Kept as long as this page is on the screen: another one begins at its title.
        let shell = cx.entity();
        let appears = move |_: &mut Window, cx: &mut Context<ScrollHandle>| {
            // Not while the window is drawn.
            cx.defer(move |cx| shell.update(cx, |this, cx| this.look_for_others(cx)));
            ScrollHandle::new()
        };
        let scroll = window.use_keyed_state(id, cx, appears).read(cx).clone();
        let moved = focused && self.empty_moved.take();
        let on_close = cx.global::<Stops>().is_on("close-empty", window);
        if moved && !on_close && self.empty_at == 0 {
            scroll.set_offset(Default::default());
        }
        let to_row = (moved && !on_close).then(|| scroll.clone());
        let to_close = (moved && on_close).then(|| scroll.clone());
        let key = self.open.as_ref().map(|o| o.key.clone()).unwrap_or_default();
        let mut list = div()
            .w(u(380.))
            .max_w_full()
            .px(u(12.))
            .child(headline(t(cx, "empty.title")).mb(u(6.)).debug_selector(|| "empty title".into()));
        if let Some(open) = &self.open {
            let place = tf(cx, "empty.where", &[("folder", &open.path.display().to_string())]);
            let account = self.words_about_agents(&choices, cx);
            let words = wrap(format!("{place} {account}")).mb(u(14.)).line_height(u(18.));
            list = list.child(words.text_color(c(theme(cx).muted)));
        }
        let place = pane.map_or(super::shell::Place::Tab, super::shell::Place::Pane);
        list = list.child(self.draw_choices(&choices, focused.then_some(self.empty_at), Some(place), to_row, cx));
        list = list.children(focused.then(|| hints(&["hint.digits", "hint.choose", "hint.start"], cx).px_0()));
        let hidden: Vec<_> = self.terminals.iter().filter(|x| x.project == key && x.tab.is_none()).cloned().collect();
        if !hidden.is_empty() {
            list = list.child(div().mt(u(18.)).mb(u(4.)).text_color(c(theme(cx).muted)).child(wrap(t(cx, "empty.running"))));
        }
        for terminal in hidden {
            let id = terminal.id.clone();
            list = list.child(
                super::palette::row(id.clone(), false, cx)
                    .aria_label(terminal.full_name())
                    .child(sign(terminal.mark, 14., cx))
                    .child(cut(terminal.full_name()).flex_1())
                    .on_click(cx.listener(move |this, _, window, cx| this.choose(&id, window, cx))),
            );
        }
        if let Some(pane) = pane {
            let close =
                button("close-empty", t(cx, "empty.close"), Kind::Plain, cx).on_click(cx.listener(move |this, _, window, cx| {
                    this.focus_pane(pane, window, cx);
                    this.close_pane(window, cx);
                }));
            list = list.child(div().relative().mt(u(14.)).flex().child(close).children(to_close.map(into_sight)));
        }
        let page = div().id(id).size_full().overflow_y_scroll().track_scroll(&scroll).py(u(12.)).flex().flex_col().items_center();
        page.child(list.flex_none().my_auto())
    }

    // ---- over the terminals ----

    fn draw_messages(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let free = self.over_the_terminals().is_none();
        let card = if free { self.draw_card(cx) } else { None };
        // A question of a teammate comes first.
        let line = if free && card.is_none() { self.draw_line_card(cx) } else { None };
        let called = if free && card.is_none() && line.is_none() { self.draw_called_card(cx) } else { None };
        let begun = self.draw_begun(window, cx);
        if card.is_none() && line.is_none() && called.is_none() && begun.is_none() && self.messages.is_empty() {
            self.has_no_lines();
            return None;
        }
        let top = TITLE_HEIGHT + self.band_height(window) + HEADER + 12.;
        let top = if self.find.is_some() { top + 40. } else { top };
        // In a very low window it lies over the band rather than below what is seen.
        let top = top.min((Self::height(window) - 192.).max(TITLE_HEIGHT));
        // The answer buttons are at the foot of the questions: beside them, or above in a small window.
        let list = self.list_from_right(window);
        let beside = Self::width(window) - QUESTIONS - list;
        let out = match self.over_the_terminals() {
            None => div().right(u(self.beside_list(MESSAGE, window) + 12.)).top(u(top)),
            Some(Overlay::Questions(_) | Overlay::Team) if beside >= MESSAGE + 24. => {
                div().right(u(list + QUESTIONS + 12.)).bottom(u(12.))
            }
            Some(Overlay::Questions(_) | Overlay::Team) => div().left(u(12.)).right(u(12.)).top(u(TITLE_HEIGHT + 12.)),
            Some(_) => div().right(u(12.)).bottom(u(12.)),
        }
        .absolute();
        let room = Self::height(window) - top - 12.;
        let mut out = out.flex().flex_col().items_end().gap(u(8.)).child(self.note_lines(cx));
        // Beside a question the note keeps its button; the question scrolls.
        out = out.when(begun.is_some() && card.is_some(), |d| d.max_h(u(room)));
        out = out.children(card.map(|card| {
            let q = self.waiting_question();
            let words = q.map(|q| format!("{} {}", title_of(q, cx), q.text)).unwrap_or_default();
            let facts = q.map(|q| self.facts_said(q, cx)).unwrap_or_default();
            telling_with(over(card, cx), words, facts)
                .max_h(u(room))
                .max_w(u(Self::width(window) - 24.))
                .overflow_y_scroll()
                .track_scroll(&cx.global::<Stops>().scroll)
        }));
        out = out.children(line.map(|line| {
            let words = self.words_of_line(cx).unwrap_or_default();
            telling(over(line, cx), words)
                .max_h(u(room))
                .max_w(u(Self::width(window) - 24.))
                .overflow_y_scroll()
                .track_scroll(&cx.global::<Stops>().scroll)
        }));
        out = out.children(called.map(|(card, words)| telling(over(card, cx), words).max_w(u(Self::width(window) - 24.))));
        // Over a window in the middle it stands at the other side: the buttons there are at the right.
        let middle = !matches!(self.over_the_terminals(), None | Some(Overlay::Questions(_) | Overlay::Team));
        let (left, begun) = if middle { (begun, None) } else { (None, begun) };
        out = out.children(begun);
        for message in &self.messages {
            out = out.child(self.draw_message(message, window, cx));
        }
        let left = left.map(|note| div().absolute().left(u(12.)).bottom(u(12.)).child(note));
        Some(div().absolute().inset_0().child(out).children(left))
    }

    /// The messages, while their menu lies over them.
    fn draw_below_menu(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let below = self.lies_below_menu(window);
        let panel = below.then(|| over(self.draw_team_panel(window, cx), cx).aria_label(t(cx, "talk.title")));
        Some(self.at_the_right(panel?, window))
    }

    /// The questions and the messages over the terminals: all the height below the title bar.
    fn at_the_right(&self, panel: Stateful<Div>, window: &Window) -> Div {
        let beside = self.list_from_right(window);
        let place = div().absolute().right(u(beside)).top(u(TITLE_HEIGHT)).bottom_0();
        place.w(u(QUESTIONS.min(Self::width(window) - beside))).child(panel.size_full().rounded(u(0.)))
    }

    /// So far from the right edge something this wide stands: beside the messages and a list there, or
    /// over them where there is no room for that.
    fn beside_list(&self, width: f32, window: &Window) -> f32 {
        let has_room = |from: &f32| Self::width(window) - from >= width + 24.;
        [self.messages_from_right(window), self.list_from_right(window)].into_iter().find(has_room).unwrap_or(0.)
    }

    fn draw_message(&self, m: &super::shell::Message, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let (id, about, mut offer) = (m.serial(), m.about.clone(), m.offer.clone());
        let picture = match (&about, m.failure) {
            (_, true) => Some(icon("sign-waiting", 14., c(t_.danger))),
            (Some(about), _) => self.terminal(about).map(|x| sign(x.mark, 14., cx)),
            _ => None,
        };
        let away = icon_button(("dismiss", id as usize), "close", t(cx, "button.close"), cx).on_click(cx.listener(
            move |this, _, _, cx| {
                cx.stop_propagation();
                this.dismiss(id, cx);
            },
        ));
        // Said for itself: a click beside it takes nothing back.
        let has_button = |offer: &mut Offer| {
            matches!(offer, Offer::TakeBack(_) | Offer::Unpin(_) | Offer::TakeOut(..) | Offer::Terminals | Offer::Artifacts)
        };
        let undo = offer.take_if(has_button).map(|offer| {
            let words = match offer {
                Offer::Unpin(_) => "button.unpin",
                Offer::TakeOut(..) => "team.change_again",
                Offer::Terminals => "cmd.settings",
                Offer::Artifacts => "artifacts.show",
                _ => "button.undo",
            };
            button(("undo", id as usize), t(cx, words), Kind::Plain, cx).h(u(24.)).px(u(10.)).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.dismiss(id, cx);
                    this.take_offer(offer.clone(), window, cx);
                },
            ))
        });
        telling(div().id(("message", id as usize)), m.text.clone())
            .occlude()
            .max_w(u(MESSAGE.min(Self::width(window) - 24.)))
            .min_h(u(36.))
            .pl(u(12.))
            .pr(u(6.))
            .py(u(6.))
            .flex()
            .items_center()
            .gap(u(9.))
            .bg(c(t_.raised))
            .border_1()
            .border_color(c(if m.failure { t_.danger } else { t_.border }))
            .rounded(u(8.))
            .children(picture)
            .child(wrap(m.text.clone()))
            .children(undo)
            .child(away)
            .child(self.note_cover())
            .when_some(offer, |d, offer| {
                let d = d.role(Role::Button).aria_label(m.text.clone());
                d.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| {
                    this.dismiss(id, cx);
                    this.take_offer(offer.clone(), window, cx);
                }))
            })
            .when_some(about, |d, about| {
                let d = d.role(Role::Button).aria_label(m.text.clone());
                d.cursor_pointer().on_click(cx.listener(move |this, _, window, cx| {
                    this.dismiss(id, cx);
                    if !this.open_if_question(&about, window, cx) && !this.open_if_message(&about, window, cx) {
                        this.choose(&about, window, cx);
                    }
                }))
            })
    }

    /// The title of what is open, and what it is about: a screen reader says them first.
    fn overlay_words(&self, overlay: &Overlay, cx: &gpui::App) -> (SharedString, SharedString) {
        let title = |key: &str| (t(cx, key), SharedString::default());
        match overlay {
            Overlay::Palette(_) => title("cmd.commands"),
            Overlay::New(new) => {
                (tf(cx, "new.title", &[("project", &self.project_name())]), self.words_about_agents(&new.choices, cx))
            }
            Overlay::Menu { title, .. } => (title.clone(), t(cx, "pane.menu")),
            Overlay::Dialog(dialog) => (dialog.title.clone(), Self::ask_words(dialog, cx).join(" ").into()),
            Overlay::End { name, .. } => (tf(cx, "end.title", &[("name", name)]), t(cx, "end.what")),
            Overlay::Restart(lines) => (t(cx, "restart.title"), lines.join(" ").into()),
            Overlay::Close(leaving) => (tf(cx, "close.title", &[("name", &leaving.names)]), leaving.lines.join(" ").into()),
            Overlay::Paste(lines) => {
                let (title, runs, first) = lines.words(cx);
                (title, format!("{runs} {}", first.join(" ")).into())
            }
            Overlay::Keys(keys) => keys.words(cx),
            Overlay::Pictures(_) => title("picture.title"),
            Overlay::Forget { name, .. } => (tf(cx, "project.forget_title", &[("name", name)]), t(cx, "project.forget_what")),
            Overlay::ToChat { id, drops } => self.to_chat_words(id, *drops, cx),
            Overlay::LogOut => (t(cx, "team.log_out_title"), self.log_out_words(cx)),
            Overlay::EndLive(to, ends) => {
                let (title, lines) = Self::end_live_words(to, ends, cx);
                (title, lines.join(" ").into())
            }
            Overlay::RemoveAccount(account) => Self::remove_account_words(account, cx),
            Overlay::Code(code) => self.code_words(code, cx),
            Overlay::Offer(reading) => {
                let (title, words) = self.reading_words(reading, cx);
                (title, words.join(" ").into())
            }
            Overlay::Give(giving) => {
                let (title, words) = self.giving_words(giving, cx);
                (title, words.join(" ").into())
            }
            Overlay::TakeOut { device, name, .. } => self.take_out_words(device, name, cx),
            Overlay::Permit(id) => (tf(cx, "mods.permit", &[("name", &self.name_of_mod(id, cx))]), t(cx, "mods.may_not")),
            Overlay::RemoveMod(id) => {
                (tf(cx, "mods.remove_title", &[("name", &self.name_of_mod(id, cx))]), t(cx, "mods.remove_what"))
            }
            Overlay::Replace(asked) => self.words_of_replacing(asked, cx),
            Overlay::Mod(id) => (self.name_of_mod(id, cx).into(), SharedString::default()),
            Overlay::Read(title, lines) => (title.clone(), lines.join(" ").into()),
            Overlay::Questions(_) => title("questions.title"),
            Overlay::Team => title("talk.title"),
            Overlay::Settings(_) => title("cmd.settings"),
            Overlay::Work(looked) => self.work_words(looked, cx),
            Overlay::Share(form) => {
                let name = form.places.first().map(|what| what_words(what, cx)).unwrap_or_default();
                (tf(cx, "share.title", &[("name", &name)]), SharedString::default())
            }
            Overlay::LiveCode => {
                let named = |code: &LiveCode| (tf(cx, "code.title", &[("login", &code.login)]), self.code_saved(code, cx));
                self.live_code.as_ref().map(named).unwrap_or_default()
            }
        }
    }

    /// The settings stand where the terminals are (`arrange-8`): those go on below, as large as they
    /// were, and the list beside them stays in use.
    fn draw_settings_place(&self, page: Page, name: SharedString, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let room = self.dock(window).1;
        let width = room.width;
        placed(room)
            .id("settings place")
            .debug_selector(|| "settings place".into())
            .role(Role::Region)
            .aria_label(name)
            .occlude()
            .overflow_hidden()
            .bg(c(theme(cx).screen))
            .track_focus(&self.over)
            .child(self.draw_settings(page, width, cx))
    }

    /// In the place of the tabs while the settings are open.
    fn draw_settings_back(&self, room: f32, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (t_, words) = (theme(cx), t(cx, "settings.back"));
        // The icon, the key and what is around them; without room for all of it the arrow is enough.
        let needs = Self::text_width(&words, FontWeight::NORMAL, window).ceil() + 14. + 2. * 8. + 2. * 14. + 24.;
        let whole = room >= needs;
        let back = mac::keeps_press(div().id("settings-back"))
            .debug_selector(|| "settings back".into())
            .role(Role::Button)
            .aria_label(words.clone())
            .when(!whole, |d| d.tooltip(tip(words.clone())))
            .flex_none()
            .px(u(14.))
            .flex()
            .items_center()
            .gap(u(8.))
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .child(icon("back", 14., c(t_.muted)))
            .when(whole, |d| d.child(cut(words)).child(small(cx).flex_none().child("Esc")));
        back.on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx)))
    }

    fn draw_overlay(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t_ = theme(cx);
        let size = window.viewport_size();
        let mut scrim = true;
        // What does not fit under the title bar is scrolled to.
        let overlay = self.over_the_terminals()?;
        let scroll = cx.global::<Stops>().scroll.clone();
        let high = |from: f32, inner: Stateful<Div>| {
            let inner = inner.max_h(u(Self::height(window) - TITLE_HEIGHT - from - 8.)).overflow_y_scroll();
            let inner = inner.track_scroll(&scroll);
            high(from).child(inner.max_w(u(Self::width(window) - 16.)))
        };
        // A menu that was opened in the window of a mod lies over it. A press there only leaves the menu.
        let below = self.mod_below_menu().map(|id| {
            let window_of_it = over(self.draw_mod_window(id, window, cx), cx).id("below a menu");
            let height = Self::height(window) - TITLE_HEIGHT - 48.;
            let window_of_it = window_of_it.max_h(u(height)).max_w(u(Self::width(window) - 16.));
            let leave = cx.listener(|this, _: &ClickEvent, window, cx| this.leave_overlay(window, cx));
            let cover = div().id("cover").absolute().inset_0().occlude().on_click(leave);
            div().absolute().inset_0().child(self::high(40.).child(window_of_it)).child(cover)
        });
        let (name, what) = self.overlay_words(overlay, cx);
        let named = |part: Stateful<Div>| part.aria_label(name.clone()).aria_description(what.clone());
        let inner = match overlay {
            Overlay::Palette(palette) => high(20., named(over(self.draw_palette(palette, window, cx), cx))),
            Overlay::New(new) => high(40., named(over(self.draw_new_terminal(new, cx), cx)).track_focus(&self.panel)),
            Overlay::Dialog(dialog) => high(40., named(over(self.draw_dialog(dialog, cx), cx))),
            Overlay::End { id, name } => high(40., named(over(self.draw_end(id, name, cx), cx))),
            Overlay::Share(form) => high(24., named(over(self.draw_share(form, cx), cx)).track_focus(&self.panel)),
            Overlay::LiveCode => high(40., named(over(self.draw_code(cx), cx))),
            Overlay::Restart(lines) => high(40., named(over(self.draw_restart(lines, cx), cx))),
            Overlay::Close(leaving) => high(40., named(over(self.draw_close(leaving, cx), cx))),
            Overlay::Paste(lines) => high(40., named(over(self.draw_paste(lines, cx), cx))),
            Overlay::Keys(keys) => high(40., named(over(self.draw_keys(keys, cx), cx))),
            Overlay::Pictures(all) => high(24., named(over(self.draw_pictures(all, cx), cx)).track_focus(&self.panel)),
            Overlay::Forget { path, name } => high(40., named(over(self.draw_forget(path, name, cx), cx))),
            Overlay::ToChat { id, drops } => high(40., named(over(self.draw_to_chat(id, *drops, cx), cx))),
            Overlay::LogOut => high(40., named(over(self.draw_log_out(cx), cx))),
            Overlay::EndLive(to, ends) => high(40., named(over(self.draw_end_live(to, ends, cx), cx))),
            Overlay::RemoveAccount(account) => high(40., named(over(self.draw_remove_account(account, cx), cx))),
            Overlay::Code(code) => high(40., named(over(self.draw_code_window(code, cx), cx))),
            Overlay::Offer(reading) => high(40., named(over(self.draw_reading(reading, window, cx), cx))),
            Overlay::Give(giving) => high(40., named(over(self.draw_giving(giving, window, cx), cx))),
            Overlay::TakeOut { device, name, back } => high(40., named(over(self.draw_take_out(device, name, *back, cx), cx))),
            Overlay::Permit(id) => high(40., named(over(self.draw_permit(id, cx), cx))),
            Overlay::RemoveMod(id) => high(40., named(over(self.draw_removal(id, cx), cx))),
            Overlay::Replace(asked) => high(40., named(over(self.draw_replacing(asked, cx), cx))),
            Overlay::Mod(id) => high(40., named(over(self.draw_mod_window(id, window, cx), cx)).track_focus(&self.panel)),
            Overlay::Read(title, lines) => high(40., named(over(self.draw_read(title, lines, cx), cx))),
            Overlay::Work(looked) => high(FROM_TOP, named(over(self.draw_work(looked, window, cx), cx)).track_focus(&self.panel)),
            Overlay::Settings(page) => return Some(self.draw_settings_place(*page, name, window, cx)),
            Overlay::Menu { title, items, at, chosen } => {
                scrim = below.is_some();
                let title_bar = if scrim { TITLE_HEIGHT } else { 0. };
                // It opens inside the window whatever was clicked.
                let length = |v: f32| px(v * Self::scale(window));
                let height = length(self.menu_height(title, items, cx)).min(size.height - px(8.));
                let left = at.x.min(size.width - length(MENU_WIDTH + 8.)).max(px(4.));
                let top = at.y.min(size.height - height - px(4.)).max(px(4.));
                let menu = named(over(self.draw_menu(title, items, *chosen, cx).max_h(height), cx))
                    .track_focus(&self.panel)
                    .role(Role::Menu);
                div().absolute().left(left).top(top - length(title_bar)).child(menu)
            }
            Overlay::Questions(_) | Overlay::Team => {
                scrim = false;
                let panel = match overlay {
                    Overlay::Team => self.draw_team_panel(window, cx),
                    Overlay::Questions(panel) => self.draw_questions(panel, cx).into_any_element(),
                    _ => div().into_any_element(),
                };
                self.at_the_right(named(over(panel, cx)), window)
            }
        };
        let shade = div().absolute().inset_0().bg(c(t_.base)).opacity(0.72);
        Some(
            div()
                .id("overlay")
                .absolute()
                .inset_0()
                // The title bar stays reachable: the marker of a connected browser is there.
                .when(scrim, |d| d.top(u(TITLE_HEIGHT)).occlude().child(shade))
                .children(below)
                .child(inner.track_focus(&self.over))
                .on_click(cx.listener(|this, ev: &ClickEvent, window, cx| {
                    // The second of a double click was meant for what opened it.
                    if ev.click_count() < 2 {
                        this.press_beside(window, cx);
                    }
                })),
        )
    }
}

/// In the middle, this far below the title bar.
fn high(from: f32) -> Div {
    div().absolute().inset_0().pt(u(from)).flex().justify_center().items_start()
}

/// A surface over the terminals. Clicks on it do not reach what is behind.
fn over(child: impl IntoElement, cx: &gpui::App) -> Stateful<Div> {
    let t_ = theme(cx);
    div()
        .id("over")
        .debug_selector(|| "over".to_owned())
        .role(Role::Dialog)
        .occlude()
        .bg(c(t_.raised))
        .border_1()
        .border_color(c(t_.border))
        .rounded(u(8.))
        .overflow_hidden()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(child)
}

fn headline(text: SharedString) -> Div {
    let mut font = ui_font(FontWeight::SEMIBOLD);
    font.family = TITLE_FONT.into();
    div().font(font).text_size(u(24.)).line_height(u(32.)).child(text)
}

fn control(id: &'static str, picture: &'static str, area: WindowControlArea, name: &str, cx: &gpui::App) -> Stateful<Div> {
    let t_ = theme(cx);
    let hover = if id == "close-window" { 0xC42B1C } else { t_.select };
    div()
        .id(id)
        .debug_selector(|| format!("control {id}"))
        .role(Role::Button)
        .aria_label(t(cx, name))
        .w(u(CONTROL))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .hover(|d| d.bg(c(hover)))
        .window_control_area(area)
        .child(icon(picture, 10., c(t_.text)))
}

/// What is wrong with the service, and what to do.
/// Over a terminal that is scrolled up: by how much, and the way back to its newest line. A press
/// there is not for the program under it.
fn draw_way_back(pane: PaneId, up: usize, view: &Entity<TerminalView>, cx: &gpui::App) -> Stateful<Div> {
    let (t_, name, id) = (theme(cx), t(cx, "pane.newest"), ElementId::from(("newest", pane.0 as usize)));
    let view = view.clone();
    let way = small(cx)
        .id(id.clone())
        .debug_selector(|| "lines up".into())
        .role(Role::Button)
        .aria_label(name.clone())
        .tooltip(tip(name))
        .px(u(8.))
        .py(u(3.))
        .flex()
        .items_center()
        .gap(u(5.))
        .bg(c(t_.raised))
        .border_1()
        .border_color(c(t_.border))
        .rounded(u(4.))
        .hover(|d| d.bg(c(t_.select)).text_color(c(t_.text)))
        .focus_visible(|d| d.border_color(c(t_.text)))
        .cursor_pointer()
        .block_mouse_except_scroll()
        .on_click(move |_, window, cx| view.update(cx, |view, cx| view.go_to_newest(window, cx)))
        .child(icon("down", 12., c(t_.muted)))
        .child(tf(cx, "pane.scrolled", &[("n", &up.to_string())]));
    stop(way, id, cx).absolute().right(u(12.)).bottom(u(8.))
}

fn trouble_words(trouble: &Trouble, cx: &gpui::App) -> (SharedString, SharedString) {
    match trouble {
        Trouble::NoCore => (t(cx, "service.no_core"), t(cx, "service.no_core_what")),
        Trouble::NotStarted(why) => (t(cx, "service.not_started"), tf(cx, "service.not_started_what", &[("why", why)])),
        Trouble::Incompatible(version) => {
            (t(cx, "service.incompatible"), tf(cx, "service.incompatible_what", &[("version", weavr_client::number(version))]))
        }
        Trouble::Lost => (t(cx, "service.lost"), t(cx, "service.lost_what")),
    }
}
