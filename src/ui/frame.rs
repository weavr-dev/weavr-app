//! The whole window, drawn: title bar with tabs, panes with their headers, and what lies over
//! them. The terminals keep their size whatever is opened.
use std::collections::HashMap;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, Render, Role, SharedString,
    Stateful, Svg, Window, WindowControlArea, deferred, div, prelude::*, px, relative,
};
use weavr_app_model::keymap::Command;
use weavr_app_model::launch;
use weavr_app_model::panes;
use weavr_app_model::watch::Mark;
use weavr_types::{Continues, PaneId, Rect, SplitDir, Tab};

use super::column::{BAR, BARS};
use super::dialogs::MENU_WIDTH;
use super::overlay::{MenuItem, Overlay};
use super::palette::hints;
use super::parts::{Kind, button, cut, icon, icon_button, logo, sign, small, telling, telling_with, wrap};
use super::questions_view::title_of;
use super::share_view::what_words;
use super::shell::{Service, Shell, TITLE_HEIGHT, at};
use super::stops::Stops;
use super::style::{TITLE_FONT, c, t, tf, theme, u, ui_font};
use crate::link::{End, Trouble};

/// How wide the questions are, at the right side of the window.
const QUESTIONS: f32 = 420.;
/// The widest message.
const MESSAGE: f32 = 460.;
const HEADER: f32 = 32.;
/// The width of one of the window's own buttons, and what is always left to move it by.
const CONTROL: f32 = 46.;
const DRAG: f32 = 24.;
/// No tab is wider.
const TAB: f32 = 200.;

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.note_what_is_shown();
        let t_ = theme(cx);
        let beside = self.column_beside(window);
        let column = beside.then(|| self.draw_column(window, cx));
        let over = (!beside && self.column_over).then(|| {
            let column = self.draw_column(window, cx);
            let away = cx.listener(|this: &mut Shell, _: &MouseDownEvent, _, cx| {
                this.column_over = false;
                cx.notify();
            });
            deferred(div().absolute().left_0().top_0().bottom_0().occlude().child(column).on_mouse_down_out(away))
        });
        let bar = self.draw_bar(window, cx);
        let band = self.draw_band(window, cx);
        let main = self.draw_main(window, cx);
        // Over a window that is open: what it did is said there.
        let messages =
            self.draw_messages(window, cx).map(|d| deferred(d).with_priority(if self.overlay.is_some() { 2 } else { 0 }));
        let overlay = self.draw_overlay(window, cx).map(|d| deferred(d).with_priority(1));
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
            .capture_key_down(cx.listener(Self::on_key))
            .on_modifiers_changed(cx.listener(|this, ev: &gpui::ModifiersChangedEvent, window, cx| {
                let ctrl = ev.modifiers.control && this.overlay.is_none();
                for (view, _) in this.views.values() {
                    view.update(cx, |view, cx| view.look_over(window.mouse_position(), ctrl, cx));
                }
            }))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                if this.drag.is_some() && ev.pressed_button == Some(MouseButton::Left) {
                    this.drag_to(ev.position, window, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if this.drag.take().is_some() {
                        this.save_layout(window, cx);
                    }
                }),
            )
            .children(column)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(bar)
                    .children(band)
                    .child(div().flex_1().min_h_0().relative().overflow_hidden().child(main)),
            )
            .children(over)
            .children(messages)
            .children(overlay)
    }
}

/// The height of a row in a list.
const FOLDER_HEIGHT: f32 = 32.;

/// The parts of the title bar that depend on its width.
struct Bar {
    /// So many bars of the weave.
    bars: usize,
    /// The button for a new terminal, and whether it says so in words.
    new: bool,
    words: bool,
    /// Tabs have a button that closes them.
    close: bool,
    /// The widest a tab can be.
    tab: f32,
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
        let Bar { bars, words, new, close, tab } = self.bar_parts(window);
        // The glance at everything goes on without the column.
        let narrow = (!self.column_beside(window)).then(|| {
            let show = icon_button("show-column", "column", t(cx, "cmd.toggle_column"), cx)
                .on_click(cx.listener(|this, _, window, cx| this.run(Command::ToggleColumn, window, cx)));
            let left = div().flex_none().pl(u(12.)).pr(u(8.)).flex().items_center().gap(u(10.)).child(show);
            left.when(bars > 0, |d| d.child(self.draw_weave(bars, cx)))
        });
        let new = new.then(|| {
            div()
                .id("new")
                .role(Role::Button)
                .aria_label(t(cx, "cmd.new_terminal"))
                .flex_none()
                .px(u(12.))
                .flex()
                .items_center()
                .gap(u(6.))
                .text_color(c(t_.muted))
                .cursor_pointer()
                .hover(|d| d.text_color(c(t_.text)).bg(c(t_.select)))
                .child(icon("plus", 14., c(t_.muted)))
                .when(words, |d| d.child(wrap(t(cx, "tab.new"))))
                .on_click(cx.listener(|this, _, window, cx| this.run(Command::NewTerminal, window, cx)))
        });
        let maximise = if window.is_maximized() { "win-restore" } else { "win-max" };
        div()
            .h(u(TITLE_HEIGHT))
            .flex_none()
            .flex()
            .items_stretch()
            .bg(c(t_.base))
            .border_b_1()
            .border_color(c(t_.line))
            .children(narrow)
            .children(self.draw_tabs(tab, close, cx))
            .children(new)
            .child(div().flex_1().min_w(u(DRAG)).window_control_area(WindowControlArea::Drag))
            .children(self.draw_browser_marker(window, cx))
            .child(control("minimise", "win-min", WindowControlArea::Min, "window.minimise", cx))
            .child(control("maximise", maximise, WindowControlArea::Max, "window.maximise", cx))
            .child(control("close-window", "win-close", WindowControlArea::Close, "window.close", cx))
    }

    /// What fits into the title bar. The name of the tab in front and the window's own buttons
    /// always do; the weave and the words give way first.
    fn bar_parts(&self, window: &Window) -> Bar {
        let (tight, browser) = (self.is_tight(window), self.remote().is_some_and(|r| !r.connected.is_empty()));
        let words = !tight;
        let crowded = tight && browser;
        let new = self.open.is_some() && !crowded;
        let mut room = self.main_width(window) - 3. * CONTROL - DRAG;
        room -= if new { 38. + if words { 46. } else { 0. } } else { 0. };
        room -= match (browser, tight) {
            (false, _) => 0.,
            (true, true) => 112.,
            (true, false) => 210.,
        };
        let beside = self.column_beside(window);
        let bars = if beside { 0. } else { ((room - 56. - TAB) / BAR).clamp(0., BARS as f32) };
        room -= if beside { 0. } else { 46. };
        Bar { bars: bars as usize, words, new, close: !crowded, tab: room.clamp(60., TAB) }
    }

    /// Many tabs are scrolled, with the one in front in sight.
    fn draw_tabs(&self, widest: f32, close: bool, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let layout = &self.open.as_ref()?.layout;
        if self.tab_in_sight.replace(Some(layout.active_tab)) != Some(layout.active_tab) {
            self.tabs.scroll_to_item(layout.active_tab);
        }
        let tabs: Vec<_> = layout.tabs.iter().enumerate().collect();
        let tabs = tabs.into_iter().map(|(i, tab)| {
            let active = i == layout.active_tab;
            self.draw_tab(i, tab, active, close, cx)
                .max_w(u(widest))
                .map(|d| if active { d.flex_none() } else { d.min_w(u(64.)) })
        });
        let strip = div().id("tabs").role(Role::TabList).min_w_0().flex().overflow_x_scroll().track_scroll(&self.tabs);
        Some(strip.children(tabs.collect::<Vec<_>>()))
    }

    fn draw_tab(&self, i: usize, tab: &Tab, active: bool, with_close: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        // The most pressing of the tab's panes.
        let mark = panes::terminals_in(tab).iter().filter_map(|id| self.terminal(id)?.mark).max();
        let name = panes::shown_name(tab, |id| self.shown_name(id));
        let said = match mark {
            Some(mark) => format!("{name}, {}", t(cx, mark.text())),
            None => name.clone(),
        };
        // The tab itself, wherever it is when it is clicked.
        let number = panes::panes(tab).first().map_or(i, |(pane, _)| pane.0 as usize);
        let (Some(to_show), Some(to_close), Some(to_ask)) = (self.spot_of_tab(i), self.spot_of_tab(i), self.spot_of_tab(i))
        else {
            return div().id(("tab", number));
        };
        let close = icon_button(("close-tab", number), "close", t(cx, "cmd.close_tab"), cx)
            .size(u(18.))
            .debug_selector(|| format!("close tab {i}"))
            .when(!active, |d| d.invisible().group_hover("tab", |d| d.visible()))
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                cx.stop_propagation();
                // The second click of two is on the tab that came to this place.
                if ev.click_count() != 2 {
                    this.close_tab_of(to_close.clone(), window, cx);
                }
            }));
        let ribbon = div()
            .absolute()
            .left(u(10.))
            .right(u(10.))
            .bottom_0()
            .h(u(3.))
            .flex()
            .child(div().w(relative(0.58)).h_full().bg(c(t_.accent)))
            .child(div().flex_1().h_full().bg(c(t_.working)));
        div()
            .id(("tab", number))
            .role(Role::Tab)
            .aria_selected(active)
            .aria_label(said)
            .group("tab")
            .relative()
            .pl(u(14.))
            .pr(u(6.))
            .flex()
            .items_center()
            .gap(u(8.))
            .cursor_pointer()
            .text_color(c(if active { t_.text } else { t_.muted }))
            .when(active, |d| d.font_weight(FontWeight::SEMIBOLD))
            .hover(|d| d.text_color(c(t_.text)))
            .children(mark.map(|mark| sign(Some(mark), 12., cx)))
            .child(cut(name).debug_selector(|| format!("tab {i}")))
            .when(with_close, |d| d.child(close))
            .when(active, |d| d.child(ribbon))
            .on_click(cx.listener(move |this, _, window, cx| {
                if let Some(index) = this.tab_at(&to_show) {
                    this.go_to_tab(index, window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    let spot = to_ask.clone();
                    let Some(index) = this.tab_at(&spot) else { return };
                    this.go_to_tab(index, window, cx);
                    let items = [Command::RenameTab, Command::CloseTab].map(|command| MenuItem::ForTab(command, spot.clone()));
                    this.open_menu(items.to_vec(), ev.position, window, cx);
                }),
            )
    }

    /// While a browser is connected, that is always on the screen and one action ends it.
    fn draw_browser_marker(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let t_ = theme(cx);
        let connected = &self.remote()?.connected;
        let first = connected.first()?;
        let text = match (Self::width(window) < 1100., connected.len() - 1) {
            (true, _) => t(cx, "remote.marker_short"),
            (_, 0) => tf(cx, "remote.marker", &[("name", &first.label)]),
            (_, n) => tf(cx, "remote.marker_more", &[("name", &first.label), ("n", &n.to_string())]),
        };
        let cut_off = button("cut-off", t(cx, "remote.cut_off"), Kind::Danger, cx)
            .h(u(24.))
            .on_click(cx.listener(|this, _, window, cx| this.cut_browsers(window, cx)));
        let marker = div().flex_none().px(u(8.)).flex().items_center().gap(u(8.)).text_color(c(t_.danger));
        let marker = marker.font_weight(FontWeight::SEMIBOLD).child(icon("browser", 14., c(t_.danger)));
        Some(marker.when(!self.is_tight(window), |d| d.child(text)).child(cut_off))
    }

    // ---- the service ----

    fn draw_band(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t_ = theme(cx);
        self.open.as_ref()?;
        let Service::Down(trouble, since) = &self.service else {
            let new = self.has_new_app().then(|| self.draw_new_app(window, cx)).flatten();
            return new.or_else(|| self.offers().then(|| self.draw_offer(window, cx)));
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
        let band =
            telling(div().id("band"), title).h(u(self.band_height(window))).flex_none().px(u(16.)).flex().bg(c(theme(cx).raised));
        band.border_b_2()
            .border_color(c(edge))
            .map(|d| if tight { d.flex_col().justify_center().gap(u(8.)) } else { d.items_center().gap(u(12.)) })
            .child(says)
            .child(row().flex_none().justify_end().children(buttons))
    }

    // ---- the main area ----

    fn draw_main(&self, window: &Window, cx: &mut Context<Self>) -> Div {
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

    fn draw_panes(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(tab) = self.open.as_ref().and_then(|o| o.layout.active()) else {
            return div().size_full().bg(c(theme(cx).screen)).child(self.draw_empty(None, true, cx));
        };
        let content: HashMap<PaneId, Option<String>> =
            panes::panes(tab).into_iter().map(|(p, id)| (p, id.map(str::to_owned))).collect();
        let mut out = div().size_full().relative();
        for (pane, rect) in self.places(window) {
            let id = content.get(&pane).cloned().flatten();
            out = out.child(self.draw_pane(pane, rect, id, pane == tab.focus, cx));
        }
        if self.alone.is_none() {
            for (i, (dir, line)) in panes::borders(tab, self.panes_area(window)).into_iter().enumerate() {
                out = out.child(self.draw_border(i, dir, line, tab.clone(), cx));
            }
        }
        out
    }

    /// A line of one pixel, with more room to take hold of it.
    fn draw_border(&self, i: usize, dir: SplitDir, line: Rect, tab: Tab, cx: &mut Context<Self>) -> Stateful<Div> {
        let middle = (line.x + line.width / 2, line.y + line.height / 2);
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
            cx.listener(move |this, _, window, cx| {
                this.drag = panes::border_near(&tab, this.panes_area(window), middle.0, middle.1, 2);
                cx.stop_propagation();
            }),
        )
    }

    fn draw_pane(&self, pane: PaneId, rect: Rect, id: Option<String>, focused: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let place = at(rect);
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
            .bg(c(t_.screen));
        let view = id.as_ref().and_then(|id| self.views.get(id)).map(|(view, _)| view.clone());
        let (Some(id), Some(view)) = (id, view) else {
            // The keyboard goes where the mouse was pressed; only that list shows a chosen row.
            let press = cx.listener(move |this, _: &MouseDownEvent, window, cx| this.focus_pane(pane, window, cx));
            return frame.on_mouse_down(MouseButton::Left, press).child(self.draw_empty(Some(pane), focused, cx));
        };
        let end = view.read(cx).end().filter(|_| matches!(self.service, Service::Up));
        let scrolled = view.read(cx).scrolled();
        let above = (scrolled > 0).then(|| {
            let label = small(cx).absolute().right(u(12.)).bottom(u(8.)).px(u(8.)).py(u(3.)).bg(c(t_.raised));
            label.border_1().border_color(c(t_.border)).rounded(u(4.)).child(tf(
                cx,
                "pane.scrolled",
                &[("n", &scrolled.to_string())],
            ))
        });
        let find = self.draw_find_bar(&id, &view, cx);
        let find = find.map(|bar| div().absolute().top(u(8.)).left(u(8.)).right(u(8.)).flex().justify_end().child(bar));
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
        let shared = terminal.as_ref().is_some_and(|t| t.shared);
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
            let alone = small(cx).id("not-alone").flex_none().cursor_pointer().child(wrap(t(cx, "pane.alone")));
            tools
                .push(alone.on_click(cx.listener(|this, _, window, cx| this.run(Command::Alone, window, cx))).into_any_element());
        }
        if shared {
            // Always on the screen while teammates may reach it; a click shows with whom, and ends it.
            let mark = small(cx).id("shared").role(Role::Button).aria_label(t(cx, "cmd.share")).flex_none().flex().items_center();
            let mark =
                mark.gap(u(5.)).px(u(6.)).cursor_pointer().text_color(c(t_.accent)).child(icon("shared", 14., c(t_.accent)));
            let mark = mark.child(wrap(t(cx, "share.mark"))).on_click(cx.listener(move |this, _, window, cx| {
                this.focus_pane(pane, window, cx);
                this.run(Command::Share, window, cx);
            }));
            tools.push(mark.into_any_element());
        }
        if focused {
            if let Some(home) = self.round.home().and_then(|home| self.shown_name(home)) {
                let back = button("back", tf(cx, "pane.back_to", &[("name", &home)]), Kind::Plain, cx).h(u(22.)).px(u(8.));
                tools.push(back.on_click(cx.listener(|this, _, window, cx| this.go_home(window, cx))).into_any_element());
            }
            let menu_for = id.to_owned();
            let split = icon_button("split", "split", t(cx, "cmd.split_right"), cx)
                .on_click(cx.listener(|this, _, window, cx| this.run(Command::SplitRight, window, cx)));
            let menu = icon_button("more", "menu", t(cx, "pane.menu"), cx).on_click(cx.listener(
                move |this, ev: &ClickEvent, window, cx| this.open_terminal_menu(&menu_for, ev.position(), window, cx),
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
            .bg(c(t_.base))
            .border_color(c(edge))
            .map(|d| if waiting { d.border_b_2() } else { d.border_b_1() })
            .text_color(c(if focused { t_.text } else { t_.muted }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.focus_pane(pane, window, cx);
                    let before = this.pressed.replace(pane);
                    if ev.click_count == 2 && before == Some(pane) {
                        this.run(Command::Alone, window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.open_terminal_menu(&header_of, ev.position, window, cx);
                }),
            )
            .child(sign(mark, 14., cx))
            .child(cut(name).flex_none().max_w(u(260.)).font_weight(FontWeight::SEMIBOLD))
            .children(stage)
            .child(cut(rest).flex_1().text_color(c(t_.muted)))
            .child(
                // Two clicks on a button are not two on the header.
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(u(8.))
                    .children(tools)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            )
    }

    /// A place without a terminal: what can be started, and what runs without a place.
    fn draw_empty(&self, pane: Option<PaneId>, focused: bool, cx: &mut Context<Self>) -> Div {
        let (choices, _) = launch::choices(crate::folders::find);
        let key = self.open.as_ref().map(|o| o.key.clone()).unwrap_or_default();
        let mut list = div().w(u(380.)).max_w_full().px(u(12.)).child(headline(t(cx, "empty.title")).mb(u(6.)));
        if let Some(open) = &self.open {
            let place = tf(cx, "empty.where", &[("folder", &open.path.display().to_string())]);
            let account = t(cx, "new.account");
            let words = wrap(format!("{place} {account}")).mb(u(14.)).line_height(u(18.));
            list = list.child(words.text_color(c(theme(cx).muted)));
        }
        let place = pane.map_or(super::shell::Place::Tab, super::shell::Place::Pane);
        list = list.child(self.draw_choices(&choices, focused.then_some(self.empty_at), Some(place), cx));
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
            list = list.child(div().mt(u(14.)).flex().child(close));
        }
        div().size_full().flex().items_center().justify_center().child(list)
    }

    // ---- over the terminals ----

    fn draw_messages(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let card = if self.overlay.is_some() { None } else { self.draw_card(cx) };
        if card.is_none() && self.messages.is_empty() {
            return None;
        }
        let top = TITLE_HEIGHT + self.band_height(window) + HEADER + 12.;
        let top = if self.find.is_some() { top + 40. } else { top };
        // In a very low window it lies over the band rather than below what is seen.
        let top = top.min((Self::height(window) - 192.).max(TITLE_HEIGHT));
        // The answer buttons are at the foot of the questions: beside them, or above in a small window.
        let beside = Self::width(window) - QUESTIONS;
        let out = match &self.overlay {
            None => div().right(u(12.)).top(u(top)),
            Some(Overlay::Questions(_)) if beside >= MESSAGE + 24. => div().right(u(QUESTIONS + 12.)).bottom(u(12.)),
            Some(Overlay::Questions(_)) => div().left(u(12.)).right(u(12.)).top(u(TITLE_HEIGHT + 12.)),
            Some(_) => div().right(u(12.)).bottom(u(12.)),
        }
        .absolute();
        let mut out = out.flex().flex_col().items_end().gap(u(8.));
        out = out.children(card.map(|card| {
            let room = Self::height(window) - top - 12.;
            let q = self.waiting_question();
            let words = q.map(|q| format!("{} {}", title_of(q, cx), q.text)).unwrap_or_default();
            let facts = q.map(|q| self.facts_said(q, cx)).unwrap_or_default();
            telling_with(over(card, cx), words, facts)
                .max_h(u(room))
                .max_w(u(Self::width(window) - 24.))
                .overflow_y_scroll()
                .track_scroll(&cx.global::<Stops>().scroll)
        }));
        for message in &self.messages {
            out = out.child(self.draw_message(message, window, cx));
        }
        Some(out)
    }

    fn draw_message(&self, m: &super::shell::Message, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let (id, about, offer) = (m.serial(), m.about.clone(), m.offer.clone());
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
            .child(away)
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
                    if !this.open_if_question(&about, window, cx) {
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
            Overlay::New(_) => (tf(cx, "new.title", &[("project", &self.project_name())]), t(cx, "new.account")),
            Overlay::Menu { title, .. } => (title.clone(), t(cx, "pane.menu")),
            Overlay::Dialog(dialog) => (dialog.title.clone(), Self::ask_words(dialog, cx).join(" ").into()),
            Overlay::End { name, .. } => (tf(cx, "end.title", &[("name", name)]), t(cx, "end.what")),
            Overlay::Close { names, .. } => (tf(cx, "close.title", &[("name", names)]), t(cx, "close.what")),
            Overlay::Forget { name, .. } => (tf(cx, "project.forget_title", &[("name", name)]), t(cx, "project.forget_what")),
            Overlay::LogOut => (t(cx, "team.log_out_title"), t(cx, "team.log_out_what")),
            Overlay::Questions(_) => title("questions.title"),
            Overlay::Settings(_) => title("cmd.settings"),
            Overlay::Share(form) => {
                let name = form.places.first().map(|what| what_words(what, cx)).unwrap_or_default();
                (tf(cx, "share.title", &[("name", &name)]), SharedString::default())
            }
        }
    }

    fn draw_overlay(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t_ = theme(cx);
        let size = window.viewport_size();
        let mut scrim = true;
        // What does not fit under the title bar is scrolled to.
        let overlay = self.overlay.as_ref()?;
        let scroll = cx.global::<Stops>().scroll.clone();
        let high = |from: f32, inner: Stateful<Div>| {
            let inner = inner.max_h(u(Self::height(window) - TITLE_HEIGHT - from - 8.)).overflow_y_scroll();
            // The settings scroll inside, beside their list of pages.
            let inner = inner.when(!matches!(overlay, Overlay::Settings(_)), |d| d.track_scroll(&scroll));
            high(from).child(inner.max_w(u(Self::width(window) - 16.)))
        };
        let (name, what) = self.overlay_words(overlay, cx);
        let named = |part: Stateful<Div>| part.aria_label(name.clone()).aria_description(what.clone());
        let inner = match overlay {
            Overlay::Palette(palette) => high(20., named(over(self.draw_palette(palette, window, cx), cx))),
            Overlay::New(new) => high(40., named(over(self.draw_new_terminal(new, cx), cx)).track_focus(&self.panel)),
            Overlay::Dialog(dialog) => high(40., named(over(self.draw_dialog(dialog, cx), cx))),
            Overlay::End { id, name } => high(40., named(over(self.draw_end(id, name, cx), cx))),
            Overlay::Share(form) => high(24., named(over(self.draw_share(form, cx), cx)).track_focus(&self.panel)),
            Overlay::Close { spot, part, names } => high(40., named(over(self.draw_close(spot, *part, names, cx), cx))),
            Overlay::Forget { path, name } => high(40., named(over(self.draw_forget(path, name, cx), cx))),
            Overlay::LogOut => high(40., named(over(self.draw_log_out(cx), cx))),
            Overlay::Settings(page) => {
                let settings = named(over(self.draw_settings(*page, window, cx), cx));
                div().absolute().inset_0().flex().items_center().justify_center().child(settings)
            }
            Overlay::Menu { title, items, at, chosen } => {
                scrim = false;
                // It opens inside the window whatever was clicked.
                let length = |v: f32| px(v * Self::scale(window));
                let height = length((items.len() + usize::from(!title.is_empty())) as f32 * 28. + 10.).min(size.height - px(8.));
                let left = at.x.min(size.width - length(MENU_WIDTH + 8.)).max(px(4.));
                let top = at.y.min(size.height - height - px(4.)).max(px(4.));
                let menu = named(over(self.draw_menu(title, items, *chosen, cx).max_h(height), cx))
                    .track_focus(&self.panel)
                    .role(Role::Menu);
                div().absolute().left(left).top(top).child(menu)
            }
            Overlay::Questions(panel) => {
                scrim = false;
                let panel = named(over(self.draw_questions(panel, cx), cx)).size_full().rounded(u(0.));
                div().absolute().right_0().top(u(TITLE_HEIGHT)).bottom_0().w(u(QUESTIONS)).max_w_full().child(panel)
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
                .child(inner.track_focus(&self.over))
                .on_click(cx.listener(|this, _, window, cx| this.press_beside(window, cx))),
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
fn trouble_words(trouble: &Trouble, cx: &gpui::App) -> (SharedString, SharedString) {
    match trouble {
        Trouble::NoCore => (t(cx, "service.no_core"), t(cx, "service.no_core_what")),
        Trouble::NotStarted(why) => (t(cx, "service.not_started"), tf(cx, "service.not_started_what", &[("why", why)])),
        Trouble::Incompatible(version) => {
            (t(cx, "service.incompatible"), tf(cx, "service.incompatible_what", &[("version", version)]))
        }
        Trouble::Lost => (t(cx, "service.lost"), t(cx, "service.lost_what")),
    }
}
