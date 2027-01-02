//! One terminal: its screen, keyboard, mouse, selection and history.
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, Hsla, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, Role,
    ScrollDelta, ScrollEvent, SharedString, Size, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, canvas, div, fill,
    point, prelude::*, px, size,
};
use tokio::sync::mpsc::UnboundedSender;
use vt100::MouseProtocolMode;
use weavr_app_model::open_paste;
use weavr_app_model::theme::Theme;
use weavr_types::Provider;

use super::clips::Clip;
use super::history_bar::Bar;
use super::keys::{self, Press};
use super::margin::{self, Light};
use super::marks::Marks;
use super::mouse::{self, Act};
use super::parts::said;
use super::pasting::{self, Paste};
use super::shell::{in_front, notify_if_seen};
use super::spoken::{Reading, Told};
use super::style::{c, mono_font, mono_size, theme};
use crate::find::{Find, Lit};
use crate::last_screen;
use crate::link::{Attachment, Colours, End, HISTORY, Screen, Send, cells};
use crate::links::{self, Cell, Link, OFFERED};

pub const PADDING: Pixels = px(10.);

pub enum TerminalEvent {
    /// The keyboard came here.
    Focused,
    /// The wheel was turned with Ctrl held.
    TextSize(i8),
    Menu(Point<Pixels>),
    /// The right mouse button on the mark of this row.
    MarkMenu(usize, Point<Pixels>),
    /// Ctrl+click on a web address.
    Open(String),
    /// On one that is only partly in sight.
    OpenCut,
    /// Something was typed.
    Typed,
    /// Something was pasted that is not sent at once, or not at all.
    Paste(Paste),
    /// Enter was pressed after the program had ended.
    Again,
    Ended,
}

pub struct TerminalView {
    pub focus: FocusHandle,
    /// What a screen reader calls it.
    pub name: SharedString,
    /// Keys are not passed on: the service is not there.
    pub frozen: bool,
    /// The agent in it, by the name people read: Shift+Enter begins a new line of the message to it.
    pub agent: Option<SharedString>,
    pub screen: Arc<Screen>,
    send: UnboundedSender<Send>,
    /// Columns and rows that fit.
    pub grid: (u16, u16),
    /// Something is held (`Shell::holds_sizes`): the program keeps the size it has.
    pub sizes_held: bool,
    /// Claude Code shows a paste of some lines as it was written (`session-12`).
    pub open_pastes: bool,
    pub bounds: Bounds<Pixels>,
    pub(super) cell: Size<Pixels>,
    selection: Option<(Cell, Cell)>,
    selecting: bool,
    /// The program gets the mouse until the button is let go; the last cell told.
    reporting: Option<Cell>,
    /// Text an input method is still composing.
    marked: String,
    wheel: f32,
    /// What the mouse does with the bar at the right.
    pub bar: Bar,
    /// The places whose marks stand there.
    pub marks: Marks,
    /// When somebody typed here last.
    typed: Option<Instant>,
    /// When its program was last sent a key or something of the mouse.
    used: Option<Instant>,
    pub find: Option<Find>,
    /// A look at new output for the search is under way.
    looking: bool,
    /// The cells of the address under the mouse while Ctrl is held.
    pub over_link: Vec<Cell>,
    pub(super) light: Option<Light>,
    /// When it was seen that the program ended.
    ended: Option<Instant>,
    /// Text was typed after that: the Enter that ends it is not one to start again.
    begun: bool,
    /// What a screen reader was told.
    pub told: Told,
    pub reading: Option<Reading>,
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Neighbouring cells with one look, drawn as one line of text.
/// Output is drawn at most this often: a program that prints without a pause must not take the
/// computer from others.
pub const DRAW_EVERY: Duration = Duration::from_millis(100);
/// So often where somebody types, scrolls or uses the mouse: that has to look smooth.
pub const DRAW_IN_USE: Duration = Duration::from_millis(33);
/// So often while nobody has the window in front of them: what they cannot see can be late. It is
/// drawn at once when they come back to it.
pub const DRAW_BESIDE: Duration = Duration::from_millis(500);
/// It counts as in use this long after that.
const USED_WITHIN: Duration = Duration::from_secs(1);
/// What comes this soon after a key is the answer to it, and is drawn at once.
const ECHO_WITHIN: Duration = Duration::from_millis(100);

/// When output of any terminal was drawn last.
struct LastDrawn(Instant);

impl gpui::Global for LastDrawn {}

/// So long after the end of a program Enter does nothing: it was meant for the program.
pub const NOT_AGAIN: Duration = Duration::from_millis(600);

struct Piece {
    row: u16,
    col: u16,
    width: u16,
    text: String,
    fg: Hsla,
    bg: Option<Hsla>,
    bold: bool,
    italic: bool,
    underline: bool,
}

/// `None` is the terminal's own colour.
fn colour(t: &Theme, colour: vt100::Color) -> Option<Hsla> {
    match colour {
        vt100::Color::Default => None,
        vt100::Color::Idx(i) => Some(c(t.indexed(i))),
        vt100::Color::Rgb(r, g, b) => Some(c(u32::from_be_bytes([0, r, g, b]))),
    }
}

impl TerminalView {
    pub fn new(name: SharedString, attachment: Attachment, window: &mut Window, cx: &mut Context<Self>) -> TerminalView {
        let Attachment { screen, send, mut dirty } = attachment;
        cx.spawn_in(window, async move |this, cx| {
            while dirty.recv().await.is_some() {
                let Ok(mut wait) = this.update_in(cx, |this, window, cx| this.wait_to_draw(window, cx)) else { return };
                while !wait.is_zero() {
                    let step = wait.min(DRAW_IN_USE);
                    cx.background_executor().timer(step).await;
                    wait -= step;
                    // Who begins to type meanwhile does not wait for the rest; nor does a window that
                    // comes to the front wait longer than what is drawn there anyway.
                    match this.update_in(cx, |this, window, cx| {
                        if this.is_in_use(cx) {
                            return true;
                        }
                        wait = if in_front(window) { wait.min(this.wait_to_draw(window, cx)) } else { wait };
                        false
                    }) {
                        Ok(true) => break,
                        Ok(false) => {}
                        Err(_) => return,
                    }
                }
                let told = this.update_in(cx, |this, window, cx| {
                    cx.set_global(LastDrawn(cx.background_executor().now()));
                    if this.end().is_some() {
                        this.ended.get_or_insert(cx.background_executor().now());
                        cx.emit(TerminalEvent::Ended);
                    } else {
                        this.ended = None;
                    }
                    this.over_link.clear();
                    this.search_again(cx);
                    this.tell_soon(window, cx);
                    notify_if_seen(window, cx);
                });
                if told.is_err() {
                    return;
                }
            }
        })
        .detach();
        let focus = cx.focus_handle();
        cx.on_focus(&focus, window, |this, window, cx| {
            this.told = Told::default();
            this.tell_soon(window, cx);
            cx.emit(TerminalEvent::Focused);
        })
        .detach();
        TerminalView {
            focus,
            name,
            frozen: false,
            agent: None,
            screen,
            send,
            // Not known before the first layout; `fit` then tells it.
            grid: (0, 0),
            sizes_held: false,
            open_pastes: true,
            bounds: Bounds::default(),
            cell: size(px(8.), px(19.)),
            selection: None,
            selecting: false,
            reporting: None,
            marked: String::new(),
            wheel: 0.,
            bar: Bar::default(),
            marks: Marks::default(),
            typed: None,
            used: None,
            find: None,
            looking: false,
            over_link: Vec::new(),
            light: None,
            ended: None,
            begun: false,
            told: Told::default(),
            reading: None,
        }
    }

    pub fn screen(&self) -> std::sync::MutexGuard<'_, crate::link::Parser> {
        self.screen.parser()
    }

    /// The screen and the way to type, for a line that somebody agreed to.
    /// While it is attached: what is typed before it told a size or after its end is lost.
    pub fn line(&self) -> Option<(Arc<Screen>, UnboundedSender<Send>)> {
        (self.grid != (0, 0) && self.end().is_none()).then(|| (self.screen.clone(), self.send.clone()))
    }

    /// Its program hears that the colours changed, if it wants to.
    pub fn tell_colours(&self, colours: Colours) {
        if self.end().is_none() && self.screen.follows_colours() {
            let _ = self.send.send(Send::Input(colours.told()));
        }
    }

    pub fn typed_within(&self, time: Duration, cx: &App) -> bool {
        self.typed.is_some_and(|typed| cx.background_executor().now().saturating_duration_since(typed) < time)
    }

    /// Where its first cell is, and the size of one.
    pub fn place(&self) -> (Point<Pixels>, Size<Pixels>) {
        (self.bounds.origin, self.cell)
    }

    /// Whether it ended long enough ago that Enter is meant for what comes after it.
    fn over_for_a_while(&self, cx: &App) -> bool {
        self.ended.is_some_and(|at| cx.background_executor().now().saturating_duration_since(at) >= NOT_AGAIN)
    }

    pub fn end(&self) -> Option<End> {
        self.screen.end()
    }

    /// Whether the service has no last screen of it, and nothing is seen here either.
    pub fn lost(&self) -> bool {
        let parser = self.screen.parser();
        let screen = parser.screen();
        self.screen.lost() && screen.scrollback_len() == 0 && screen.contents().trim().is_empty()
    }

    /// Whether the conversation of the agent that ended here goes on, if the service said so.
    pub fn continues(&self) -> Option<weavr_types::Continues> {
        *self.screen.continues.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Lines the view is above the newest one.
    pub fn scrolled(&self) -> usize {
        self.screen.parser().screen().scrollback()
    }

    pub fn version(&self) -> usize {
        self.screen.version()
    }

    /// What comes now is likely the answer to a key.
    pub fn answers(&self, now: Instant) -> bool {
        self.typed.is_some_and(|typed| now.saturating_duration_since(typed) < ECHO_WITHIN)
    }

    fn is_in_use(&self, cx: &App) -> bool {
        self.used.is_some_and(|used| cx.background_executor().now().saturating_duration_since(used) < USED_WITHIN)
    }

    /// How long new output waits before it is drawn. All terminals wait for the same moment, for
    /// each time costs as much as drawing the whole window. Where nobody has the window in front of
    /// them it waits longer: what they cannot see can be late.
    fn wait_to_draw(&self, window: &Window, cx: &App) -> Duration {
        let now = cx.background_executor().now();
        if self.answers(now) || self.end().is_some() {
            return Duration::ZERO;
        }
        let every = match in_front(window) {
            false => DRAW_BESIDE,
            true if self.is_in_use(cx) => DRAW_IN_USE,
            true => DRAW_EVERY,
        };
        let last = cx.try_global::<LastDrawn>().map(|last| last.0 + every);
        last.map(|next| next.saturating_duration_since(now)).unwrap_or_default()
    }

    // ---- find ----

    pub fn open_find(&mut self, cx: &mut Context<Self>) {
        self.screen.follow(true);
        self.selection = None;
        let gone = self.screen.gone();
        self.find = Some(Find::new(self.screen.parser().screen_mut(), gone, Instant::now()));
        cx.notify();
    }

    /// The view stays where it is.
    pub fn close_find(&mut self, cx: &mut Context<Self>) {
        self.screen.follow(false);
        self.find = None;
        cx.notify();
    }

    pub fn find_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            self.screen.hold(true);
            find.set(text, self.screen.parser().screen_mut());
            cx.notify();
        }
    }

    pub fn find_next(&mut self, older: bool, cx: &mut Context<Self>) {
        if let Some(find) = &mut self.find {
            self.screen.hold(true);
            let mut parser = self.screen.parser();
            if find.stale {
                find.read_again(parser.screen_mut(), self.screen.gone(), Instant::now());
            }
            find.step(older, parser.screen_mut());
            cx.notify();
        }
    }

    /// New output is searched too, but not more often than somebody can read.
    fn search_again(&mut self, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else { return };
        find.stale = true;
        let wait = find.due().saturating_duration_since(Instant::now());
        if wait.is_zero() {
            find.read_again(self.screen.parser().screen_mut(), self.screen.gone(), Instant::now());
        } else if !std::mem::replace(&mut self.looking, true) {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |this: &mut TerminalView, cx| {
                    this.looking = false;
                    this.search_again(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    // ---- web addresses ----

    fn link_at(&self, at: Point<Pixels>) -> Option<(Vec<Cell>, Link)> {
        if !self.bounds.contains(&at) {
            return None;
        }
        links::at(self.screen.parser().screen(), self.grid, self.cell_at(at))
    }

    /// Underlines the address at `at` when a click there would open it.
    pub fn look_over(&mut self, at: Point<Pixels>, ctrl: bool, cx: &mut Context<Self>) {
        let over = match ctrl.then(|| self.link_at(at)).flatten() {
            Some((cells, Link::Whole(_))) => cells,
            _ => Vec::new(),
        };
        if self.over_link != over {
            self.over_link = over;
            cx.notify();
        }
    }

    /// What a menu opened at `at` offers: the address there, or else the last few in sight.
    pub fn links_for(&self, at: Point<Pixels>) -> Vec<String> {
        if let Some((_, Link::Whole(address))) = self.link_at(at) {
            return vec![address];
        }
        let mut all = links::in_sight(self.screen.parser().screen(), self.grid);
        all.truncate(OFFERED);
        all
    }

    fn input(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if bytes.is_empty() || self.frozen {
            return;
        }
        if self.end().is_some() {
            if bytes != b"\r" {
                self.begun |= !bytes.starts_with(b"\x1b");
            } else if !std::mem::take(&mut self.begun) && self.over_for_a_while(cx) {
                cx.emit(TerminalEvent::Again);
            }
            return;
        }
        self.selection = None;
        self.typed = Some(cx.background_executor().now());
        self.used = self.typed;
        // Whoever types wants to see the answer, also with a search open.
        self.screen.hold(false);
        self.screen.parser().screen_mut().set_scrollback(0);
        let _ = self.send.send(Send::Input(bytes));
        cx.emit(TerminalEvent::Typed);
        cx.notify();
    }

    pub fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(clip) = Clip::read(cx) else { return };
        // The window says why no key arrives.
        if self.frozen {
            return;
        }
        if self.end().is_some() {
            // The Enter behind it belongs to it, and does not start the program again.
            self.begun = true;
            return cx.emit(TerminalEvent::Paste(Paste::Nowhere));
        }
        // A shell may need a key, and has no use for a picture.
        let text = match (clip, self.agent.is_some()) {
            (Clip::Picture(image), true) => return cx.emit(TerminalEvent::Paste(Paste::Picture(image))),
            (Clip::Picture(_), false) => return cx.emit(TerminalEvent::Paste(Paste::NoAgent)),
            (Clip::Text(text), true) if text.len() <= pasting::MOST && Clip::has_keys(&text) => {
                return cx.emit(TerminalEvent::Paste(Paste::Keys(text)));
            }
            (Clip::Text(text), _) => text,
        };
        if text.len() > pasting::MOST {
            cx.emit(TerminalEvent::Paste(Paste::TooLong));
        } else if text.contains(['\r', '\n']) && !self.takes_whole() {
            cx.emit(TerminalEvent::Paste(Paste::Asks(text)));
        } else {
            self.put_in(&text, cx);
        }
    }

    /// Whether the program asked to get a paste as one piece.
    fn takes_whole(&self) -> bool {
        self.screen.parser().screen().bracketed_paste()
    }

    /// What was pasted, after any question; `false` if no program is there to get it.
    pub fn put_in(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        if self.frozen || self.end().is_some() {
            return false;
        }
        // An escape in the pasted text must not end the bracket early.
        let text = text.replace("\r\n", "\r").replace('\n', "\r").replace('\x1b', "");
        let text = if self.takes_whole() {
            let open = self.open_pastes && self.agent.as_deref() == Some(Provider::ClaudeCode.name());
            let pieces = if open { open_paste::pieces(&text) } else { None };
            let one = |piece: &str| format!("\x1b[200~{piece}\x1b[201~");
            pieces.map_or_else(|| one(&text), |pieces| pieces.into_iter().map(one).collect())
        } else {
            text
        };
        self.input(text.into_bytes(), cx);
        true
    }

    /// Copies the selection; `false` if there is none.
    pub fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((from, to)) = self.selected() else { return false };
        let text = self.screen.parser().screen().contents_between(from.0, from.1, to.0, to.1 + 1);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.selection = None;
        cx.notify();
        true
    }

    pub fn selected(&self) -> Option<(Cell, Cell)> {
        self.selection.map(|(a, b)| if a <= b { (a, b) } else { (b, a) })
    }

    fn key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.is_held && self.end().is_some() {
            return cx.stop_propagation();
        }
        if let Some(up) = keys::reads_back(ev)
            && !self.screen.parser().screen().alternate_screen()
        {
            self.read_back(up, cx);
            return cx.stop_propagation();
        }
        if self.agent.is_some() && keys::is_new_line(ev) {
            self.input(keys::NEW_LINE.to_vec(), cx);
            return cx.stop_propagation();
        }
        let app_cursor = self.screen.parser().screen().application_cursor();
        match keys::press(ev, app_cursor, self.selection.is_some()) {
            Press::Text => return,
            Press::Bytes(bytes) => self.input(bytes, cx),
            Press::Copy => {
                self.copy(cx);
            }
            Press::Paste => self.paste(cx),
        }
        // Handled: Windows must not make a character of it as well.
        cx.stop_propagation();
    }

    /// The history, by most of what is seen.
    pub fn read_back(&mut self, up: bool, cx: &mut Context<Self>) {
        let page = usize::from(self.grid.1.saturating_sub(2).max(1));
        self.scroll_from(|now| if up { now + page } else { now.saturating_sub(page) }, cx);
    }

    /// To the newest line, which stays in sight from then on, also with a search open.
    pub fn to_newest(&mut self, cx: &mut Context<Self>) {
        self.screen.hold(false);
        self.scroll_from(|_| 0, cx);
    }

    /// The same for a press beside the text: it gives the terminal the keyboard as one in it does.
    pub fn go_to_newest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.to_newest(cx);
        window.focus(&self.focus, cx);
    }

    /// From so many rows above the newest one to so many, or as far as the history goes. No output
    /// comes in between.
    fn scroll_from(&mut self, to: impl FnOnce(usize) -> usize, cx: &mut Context<Self>) {
        let mut parser = self.screen.parser();
        let now = parser.screen().scrollback();
        parser.screen_mut().set_scrollback(to(now));
        drop(parser);
        self.scrolled_away(cx);
    }

    /// The view shows another part of the history: other text is in the cells that were selected.
    pub fn scrolled_away(&mut self, cx: &mut Context<Self>) {
        self.selection = None;
        cx.notify();
    }

    pub fn cell_at(&self, at: Point<Pixels>) -> Cell {
        let col = ((at.x - self.bounds.left()) / self.cell.width).max(0.) as u16;
        let row = ((at.y - self.bounds.top()) / self.cell.height).max(0.) as u16;
        (row.min(self.grid.1.saturating_sub(1)), col.min(self.grid.0.saturating_sub(1)))
    }

    /// Tells the program about the mouse if it asked for it.
    fn report(&mut self, act: Act, at: Cell, cx: &App) -> bool {
        let bytes = {
            let parser = self.screen.parser();
            let screen = parser.screen();
            mouse::report(screen.mouse_protocol_mode(), screen.mouse_protocol_encoding(), act, at.0, at.1)
        };
        let Some(bytes) = bytes.filter(|_| !self.frozen && self.end().is_none()) else { return false };
        self.used = Some(cx.background_executor().now());
        self.send.send(Send::Input(bytes)).is_ok()
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let at = self.cell_at(ev.position);
        cx.notify();
        // The program hears nothing of a Ctrl+click on an address; every other press is its own.
        if keys::opens_links(&ev.modifiers)
            && let Some((_, link)) = self.link_at(ev.position)
        {
            self.selection = None;
            if ev.click_count > 1 {
                return;
            }
            return cx.emit(match link {
                Link::Whole(address) => TerminalEvent::Open(address),
                Link::Cut => TerminalEvent::OpenCut,
            });
        }
        // Shift keeps the mouse for selecting.
        if !ev.modifiers.shift && self.report(Act::Press, at, cx) {
            self.selection = None;
            self.reporting = Some(at);
            return;
        }
        self.selecting = true;
        self.selection = Some(match ev.click_count {
            2 => self.word_at(at),
            n if n > 2 => ((at.0, 0), (at.0, self.grid.0.saturating_sub(1))),
            _ => (at, at),
        });
    }

    fn word_at(&self, at: Cell) -> (Cell, Cell) {
        let parser = self.screen.parser();
        let filled = |col: u16| {
            let cell = parser.screen().cell(at.0, col);
            cell.is_some_and(|c| c.is_wide_continuation() || !c.contents().trim().is_empty())
        };
        if !filled(at.1) {
            return (at, at);
        }
        let start = (0..=at.1).rev().take_while(|c| filled(*c)).last().unwrap_or(at.1);
        let end = (at.1..self.grid.0).take_while(|c| filled(*c)).last().unwrap_or(at.1);
        ((at.0, start), (at.0, end))
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.look_over(ev.position, keys::opens_links(&ev.modifiers) && ev.pressed_button.is_none(), cx);
        if ev.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let at = self.cell_at(ev.position);
        if let Some(last) = self.reporting {
            if last != at {
                self.reporting = Some(at);
                self.report(Act::Drag, at, cx);
            }
        } else if self.selecting
            && ev.position != self.bounds.origin
            && let Some((_, head)) = &mut self.selection
        {
            *head = at;
            cx.notify();
        }
    }

    fn mouse_up(&mut self, ev: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.reporting.take().is_some() {
            let at = self.cell_at(ev.position);
            self.report(Act::Release, at, cx);
        }
        self.selecting = false;
        // A plain click selects nothing.
        if ev.click_count == 1 && self.selection.is_some_and(|(a, b)| a == b) {
            self.selection = None;
            cx.notify();
        }
    }

    fn scroll(&mut self, ev: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.wheel += match ev.delta {
            ScrollDelta::Lines(d) => d.y,
            ScrollDelta::Pixels(d) => d.y / self.cell.height,
        };
        let lines = self.wheel.trunc();
        self.wheel -= lines;
        if lines == 0. {
            return;
        }
        if ev.modifiers.control {
            cx.emit(TerminalEvent::TextSize(if lines > 0. { 1 } else { -1 }));
            return;
        }
        let at = self.cell_at(ev.position);
        let act = if lines > 0. { Act::WheelUp } else { Act::WheelDown };
        if !ev.modifiers.shift && self.screen.parser().screen().mouse_protocol_mode() != MouseProtocolMode::None {
            for _ in 0..lines.abs().min(20.) as usize {
                self.report(act, at, cx);
            }
            return;
        }
        if self.screen.parser().screen().alternate_screen() {
            // A full-screen program has no history of ours: the wheel is its arrow keys.
            let arrow: &[u8] = if lines > 0. { b"\x1b[A" } else { b"\x1b[B" };
            if !self.frozen {
                self.used = Some(cx.background_executor().now());
                let _ = self.send.send(Send::Input(arrow.repeat(lines.abs() as usize)));
            }
            return;
        }
        self.scroll_from(|now| (now as f32 + lines).max(0.) as usize, cx);
    }

    /// Tells the terminal its new size when what fits has changed. While something is held it keeps
    /// the one it has: the first drawing afterwards tells it.
    fn fit(&mut self, bounds: Bounds<Pixels>, cell: Size<Pixels>, cx: &mut Context<Self>) {
        if self.bounds.size != bounds.size {
            self.place_marks_again(cx);
        }
        self.bounds = bounds;
        self.cell = cell;
        let cols = (bounds.size.width / cell.width).floor().clamp(2., 1000.) as u16;
        let rows = (bounds.size.height / cell.height).floor().clamp(1., 1000.) as u16;
        if self.grid != (cols, rows) && !self.keeps_size() {
            self.grid = (cols, rows);
            self.selection = None;
            self.marks.laid_out_anew();
            if self.end().is_none() {
                self.screen.parser().set_size(cells(rows), cells(cols));
                let _ = self.send.send(Send::Resize(cols, rows));
            }
        }
        // Also when it ended just now, or was drawn for a pane of another height.
        if self.end().is_some() {
            let mut parser = self.screen.parser();
            if parser.screen().size().0 != cells(rows) {
                last_screen::lay_out(&mut parser, cells(rows), HISTORY);
            }
        }
        let mut parser = self.screen.parser();
        if let Some(find) = self.find.as_mut().filter(|find| find.is_another(parser.screen())) {
            find.read_again(parser.screen_mut(), self.screen.gone(), Instant::now());
        }
    }

    /// A program that ended gets no size. Its last lines are laid out above what is said below them.
    fn keeps_size(&self) -> bool {
        self.sizes_held && self.end().is_none()
    }

    fn pieces(&self, t: &Theme) -> (Vec<Piece>, Option<Cell>) {
        self.screen.drawn();
        let parser = self.screen.parser();
        let screen = parser.screen();
        let (cols, rows) = self.grid;
        let mut out: Vec<Piece> = Vec::new();
        for row in 0..rows {
            let mut open = false;
            for col in 0..cols {
                let Some(cell) = screen.cell(row, col) else { break };
                if cell.is_wide_continuation() {
                    open = false;
                    continue;
                }
                let mut fg = colour(t, cell.fgcolor()).unwrap_or(c(t.text));
                let mut bg = colour(t, cell.bgcolor());
                if cell.inverse() {
                    (fg, bg) = (bg.unwrap_or(c(t.screen)), Some(fg));
                }
                if cell.dim() {
                    fg.a = 0.7;
                }
                let blank = !cell.has_contents();
                if blank && bg.is_none() && !cell.underline() {
                    open = false;
                    continue;
                }
                let wide = cell.is_wide();
                let text = if blank { " " } else { cell.contents() };
                let look = (fg, bg, cell.bold(), cell.italic(), cell.underline());
                if open
                    && !wide
                    && let Some(p) = out.last_mut()
                    && (p.fg, p.bg, p.bold, p.italic, p.underline) == look
                {
                    p.text.push_str(text);
                    p.width += 1;
                    continue;
                }
                let (fg, bg, bold, italic, underline) = look;
                out.push(Piece {
                    row,
                    col,
                    width: if wide { 2 } else { 1 },
                    text: text.to_owned(),
                    fg,
                    bg,
                    bold,
                    italic,
                    underline,
                });
                open = !wide;
            }
        }
        let shown = !screen.hide_cursor() && screen.scrollback() == 0 && self.end().is_none();
        (out, shown.then(|| screen.cursor_position()))
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let t = theme(cx);
        let font_size = mono_size(cx);
        let at = |row: u16, col: u16| {
            point(bounds.left() + self.cell.width * f32::from(col), bounds.top() + self.cell.height * f32::from(row))
        };
        let area = |row, col, width: u16| Bounds::new(at(row, col), size(self.cell.width * f32::from(width), self.cell.height));
        let (pieces, cursor) = self.pieces(&t);
        for p in &pieces {
            if let Some(bg) = p.bg {
                window.paint_quad(fill(area(p.row, p.col, p.width), bg));
            }
        }
        self.paint_light(bounds, window, cx);
        if let Some((from, to)) = self.selected() {
            for row in from.0..=to.0 {
                let left = if row == from.0 { from.1 } else { 0 };
                let right = if row == to.0 { to.1 + 1 } else { self.grid.0 };
                window.paint_quad(fill(area(row, left, right.saturating_sub(left)), c(t.accent).opacity(0.28)));
            }
        }
        let lit = self.find.as_ref().map(|find| find.lit(self.screen.parser().screen())).unwrap_or_default();
        for Lit { row, from, to, used } in lit {
            let place = area(row, from, (to + 1).saturating_sub(from));
            window.paint_quad(fill(place, c(t.accent).opacity(0.28)));
            if used {
                // Not by its colour alone.
                window.paint_quad(gpui::outline(place, c(t.accent), gpui::BorderStyle::Solid));
            }
        }
        for (row, col) in &self.over_link {
            let cell = area(*row, *col, 1);
            let line = Bounds::new(point(cell.left(), cell.bottom() - px(2.)), size(cell.size.width, px(1.)));
            window.paint_quad(fill(line, c(t.accent)));
        }
        let focused = self.focus.is_focused(window) && window.is_window_active();
        let mut under = None;
        if let Some((row, col)) = cursor.filter(|(r, col)| *r < self.grid.1 && *col < self.grid.0) {
            let block = area(row, col, 1);
            if focused {
                window.paint_quad(fill(block, c(t.accent)));
                under = Some((row, col));
            } else {
                window.paint_quad(gpui::outline(block, c(t.muted), gpui::BorderStyle::Solid));
            }
        }
        for p in pieces {
            let run = TextRun {
                len: p.text.len(),
                font: mono_font(p.bold, p.italic, cx),
                color: p.fg,
                background_color: None,
                underline: p.underline.then_some(UnderlineStyle { color: Some(p.fg), thickness: px(1.), wavy: false }),
                strikethrough: None,
            };
            let count = p.text.chars().count();
            // The letter under a full cursor is drawn in the colour made for that background.
            let letter = under
                .filter(|(r, col)| p.width as usize == count && *r == p.row && (p.col..p.col + p.width).contains(col))
                .and_then(|(_, col)| p.text.char_indices().nth(usize::from(col - p.col)))
                .map(|(i, ch)| (i, ch.len_utf8()));
            let runs = match letter {
                Some((start, len)) => {
                    let part = |len, color| TextRun { len, color, ..run.clone() };
                    let parts = [part(start, p.fg), part(len, c(t.on_fill)), part(p.text.len() - start - len, p.fg)];
                    parts.into_iter().filter(|r| r.len > 0).collect()
                }
                None => vec![run],
            };
            let forced = (usize::from(p.width) == count).then_some(self.cell.width);
            let line = window.text_system().shape_line(p.text.into(), font_size, &runs, forced);
            let _ = line.paint(at(p.row, p.col), self.cell.height, TextAlign::Left, None, window, cx);
        }
        if !self.marked.is_empty()
            && let Some((row, col)) = cursor
        {
            let run = TextRun {
                len: self.marked.len(),
                font: mono_font(false, false, cx),
                color: c(t.text),
                background_color: Some(c(t.select)),
                underline: Some(UnderlineStyle { color: Some(c(t.text)), thickness: px(1.), wavy: false }),
                strikethrough: None,
            };
            let line = window.text_system().shape_line(self.marked.clone().into(), font_size, &[run], None);
            let _ = line.paint(at(row, col), self.cell.height, TextAlign::Left, None, window, cx);
        }
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (before, during) = (cx.entity(), cx.entity());
        let t = theme(cx);
        let rows = self.rows(window, cx);
        let told = (!self.told.text.is_empty()).then(|| said(div().id("told").absolute().size_0(), self.told.text.clone()));
        let terminal = div()
            .id("terminal")
            .role(Role::Terminal)
            .aria_label(self.name.clone())
            .size_full()
            .p(PADDING)
            .pl(margin::WIDTH)
            .bg(c(t.screen))
            .when(self.frozen, |d| d.opacity(0.65))
            .track_focus(&self.focus)
            .map(|d| if self.over_link.is_empty() { d.cursor_text() } else { d.cursor_pointer() })
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    if !this.copy(cx) {
                        window.focus(&this.focus, cx);
                        cx.emit(TerminalEvent::Menu(ev.position));
                    }
                }),
            )
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let font_size = mono_size(cx);
                        let text = window.text_system();
                        let id = text.resolve_font(&mono_font(false, false, cx));
                        let width = text.ch_advance(id, font_size).unwrap_or(px(8.));
                        let height = (font_size * 1.46).round();
                        before.update(cx, |t, cx| t.fit(bounds, size(width, height), cx));
                    },
                    move |bounds, (), window, cx| {
                        let focus = during.read(cx).focus.clone();
                        window.handle_input(&focus, ElementInputHandler::new(bounds, during.clone()), cx);
                        // One that keeps its size can be larger than its place is by now.
                        let mask = during.read(cx).keeps_size().then_some(ContentMask { bounds });
                        window.with_content_mask(mask, |window| during.update(cx, |t, cx| t.paint(bounds, window, cx)));
                    },
                )
                .size_full(),
            )
            .when_some(rows, |d, rows| d.a11y_synthetic_children(move |tree| rows.build(tree)));
        self.look_for_marks(window, cx);
        let bar = self.draw_bar(window, cx);
        let (marks, card) = self.draw_marks(window, cx);
        let signs = self.draw_signs(cx);
        div().relative().size_full().child(terminal).children(signs).children(bar).children(marks).children(card).children(told)
    }
}

/// Text that Windows made: letters, AltGr characters, dead keys, input methods, dictation.
impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked.clear();
    }

    fn replace_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        self.marked.clear();
        self.input(text.as_bytes().to_vec(), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = text.to_owned();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (row, col) = self.screen.parser().screen().cursor_position();
        let origin = point(bounds.left() + self.cell.width * f32::from(col), bounds.top() + self.cell.height * f32::from(row));
        Some(Bounds::new(origin, self.cell))
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}
