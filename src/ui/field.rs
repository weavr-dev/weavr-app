//! Text to type into: letters, dead keys and input methods, selection, clipboard. One line, for
//! messages several, and for a mod also one line that is shown in several rows.
use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Font,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Render, Role, ScrollHandle, ShapedLine,
    SharedString, StyledText, TextAlign, TextLayout, TextRun, UTF16Selection, UnderlineStyle, Window, canvas, div, fill, point,
    prelude::*, px, size,
};
use weavr_app_model::mac::{MAC, in_a_line};
use weavr_app_model::writing::{self, Written};

use super::clips::Clip;
use super::keys::with_cmd;
use super::rows::Rows;
use super::stops::bring;
use super::style::{c, mono_font, theme, u, ui_font};

/// A field of several rows grows up to so many, then it scrolls.
pub const ROWS: usize = 6;
/// The same for one line that is shown in rows.
pub const WRAPPED: usize = 8;
const ROW: f32 = 20.;

pub enum FieldEvent {
    Changed,
    /// A picture or a key was pasted; whoever holds the field does the rest ([`Field::hands_on`]).
    Clip(Clip),
}

pub struct Field {
    pub focus: FocusHandle,
    /// What a screen reader calls it.
    pub name: SharedString,
    /// Shown while nothing is in it.
    pub hint: SharedString,
    mono: bool,
    hands_on: bool,
    text: String,
    /// Where the selection began and where the cursor is, in bytes.
    anchor: usize,
    head: usize,
    marked: Option<Range<usize>>,
    shaped: Option<ShapedLine>,
    bounds: Bounds<Pixels>,
    /// With several rows.
    many: Option<Many>,
}

#[derive(Default)]
struct Many {
    /// It is one line all the same: Enter belongs to whoever holds the field.
    one_line: bool,
    rows: Rows,
    scroll: ScrollHandle,
    /// How far from the left the cursor was when it began to go up or down.
    from_left: Option<Pixels>,
    /// Where the cursor was when it was last brought into sight.
    seen: Option<usize>,
}

impl EventEmitter<FieldEvent> for Field {}

impl Focusable for Field {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Field {
    pub fn new(name: SharedString, hint: SharedString, text: &str, mono: bool, cx: &mut Context<Self>) -> Field {
        Field {
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            name,
            hint,
            mono,
            hands_on: false,
            text: text.to_owned(),
            anchor: 0,
            head: text.len(),
            marked: None,
            shaped: None,
            bounds: Bounds::default(),
            many: None,
        }
    }

    /// Grows with its text. Whoever holds it decides which Enter begins a row and which does not
    /// get here.
    pub fn of_rows(name: SharedString, hint: SharedString, text: &str, cx: &mut Context<Self>) -> Field {
        Field { many: Some(Many::default()), ..Field::new(name, hint, text, false, cx) }
    }

    /// Hands on what is pasted and more than words.
    pub fn hands_on(mut self) -> Field {
        self.hands_on = true;
        self
    }

    /// Whether one line is shown in several rows, as far as it needs them. What is written stays.
    pub fn wrap(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.many.is_some() == on {
            return;
        }
        self.many = on.then(|| Many { one_line: true, ..Many::default() });
        self.shaped = None;
        // Each becomes a single space, so the cursor stays where it is.
        self.text = self.text.replace(['\r', '\n', '\t'], " ");
        cx.notify();
    }

    /// Whether Enter begins a line in it.
    fn has_lines(&self) -> bool {
        self.many.as_ref().is_some_and(|many| !many.one_line)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.anchor = 0;
        self.go(self.text.len(), true, cx);
    }

    pub fn set(&mut self, text: &str, cx: &mut Context<Self>) {
        self.write(Written { text: text.to_owned(), cursor: text.len() }, cx);
    }

    /// Another text, and where one goes on in it.
    pub fn write(&mut self, written: Written, cx: &mut Context<Self>) {
        self.text = written.text;
        self.go(written.cursor, false, cx);
        self.marked = None;
        cx.emit(FieldEvent::Changed);
        cx.notify();
    }

    /// How high its rows were drawn.
    pub fn height(&self) -> Pixels {
        self.many.as_ref().map_or(self.bounds.size.height, |many| many.scroll.bounds().size.height)
    }

    /// As if it had been typed.
    pub fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        self.replace(self.selected(), text, cx);
    }

    pub fn cursor(&self) -> usize {
        self.head
    }

    /// An input method is still making a sign: Enter belongs to it.
    pub fn is_marked(&self) -> bool {
        self.marked.is_some()
    }

    pub fn selected(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn before(&self, at: usize) -> usize {
        writing::before(&self.text, at)
    }

    fn after(&self, at: usize) -> usize {
        writing::after(&self.text, at)
    }

    fn word_before(&self, at: usize) -> usize {
        let head = self.text[..at].trim_end_matches(|ch: char| !ch.is_alphanumeric());
        head.trim_end_matches(char::is_alphanumeric).len()
    }

    fn word_after(&self, at: usize) -> usize {
        let tail = self.text[at..].trim_start_matches(|ch: char| !ch.is_alphanumeric());
        self.text.len() - tail.trim_start_matches(char::is_alphanumeric).len()
    }

    fn go(&mut self, to: usize, keep: bool, cx: &mut Context<Self>) {
        self.head = to;
        if !keep {
            self.anchor = to;
        }
        if let Some(many) = &mut self.many {
            many.from_left = None;
        }
        cx.notify();
    }

    /// Up in the first row goes to the beginning, down in the last one to the end.
    fn go_beside(&mut self, down: bool, keep: bool, cx: &mut Context<Self>) {
        let Some(many) = &self.many else { return };
        let x = many.from_left.unwrap_or_else(|| many.rows.x(self.head));
        let to = many.rows.beside(self.head, down, x, &self.text);
        self.go(to.unwrap_or(if down { self.text.len() } else { 0 }), keep, cx);
        if let Some(many) = &mut self.many {
            many.from_left = to.map(|_| x);
        }
    }

    /// Where its row begins and ends.
    fn ends(&self) -> (usize, usize) {
        self.many.as_ref().map_or((0, self.text.len()), |many| many.rows.ends(self.head, &self.text))
    }

    fn replace(&mut self, range: Range<usize>, with: &str, cx: &mut Context<Self>) {
        let with = with.replace("\r\n", "\n");
        let with = match self.has_lines() {
            true => with.replace('\r', "\n").replace('\t', "    "),
            // One line only.
            false => with.replace(['\r', '\n', '\t'], " "),
        };
        self.text.replace_range(range.clone(), &with);
        self.go(range.start + with.len(), false, cx);
        self.marked = None;
        cx.emit(FieldEvent::Changed);
        cx.notify();
    }

    fn key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.prefer_character_input {
            return;
        }
        let m = ev.keystroke.modifiers;
        let selected = self.selected();
        let (key, by_word) = in_a_line(MAC, &ev.keystroke.key, m.alt, m.platform);
        match (key, m.control || by_word || with_cmd(ev).is_some()) {
            ("left", false) if !m.shift && !selected.is_empty() => self.go(selected.start, false, cx),
            ("right", false) if !m.shift && !selected.is_empty() => self.go(selected.end, false, cx),
            ("left", false) => self.go(self.before(self.head), m.shift, cx),
            ("right", false) => self.go(self.after(self.head), m.shift, cx),
            ("left", true) => self.go(self.word_before(self.head), m.shift, cx),
            ("right", true) => self.go(self.word_after(self.head), m.shift, cx),
            ("up" | "down", false) if self.many.is_some() => self.go_beside(ev.keystroke.key == "down", m.shift, cx),
            ("enter", false) if self.has_lines() => self.replace(selected, "\n", cx),
            ("home", false) => self.go(self.ends().0, m.shift, cx),
            ("end", false) => self.go(self.ends().1, m.shift, cx),
            ("home", true) => self.go(0, m.shift, cx),
            ("end", true) => self.go(self.text.len(), m.shift, cx),
            ("backspace" | "delete", _) if !selected.is_empty() => self.replace(selected, "", cx),
            ("backspace", false) => self.replace(self.before(self.head)..self.head, "", cx),
            ("backspace", true) => self.replace(self.word_before(self.head)..self.head, "", cx),
            ("delete", false) => self.replace(self.head..self.after(self.head), "", cx),
            ("delete", true) => self.replace(self.head..self.word_after(self.head), "", cx),
            ("a", true) => {
                self.select_all(cx);
            }
            ("c" | "x", true) => {
                if !selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.text[selected.clone()].to_owned()));
                    if ev.keystroke.key == "x" {
                        self.replace(selected, "", cx);
                    }
                }
            }
            ("v", true) => match Clip::read(cx) {
                Some(Clip::Text(text)) if !self.hands_on || !Clip::has_keys(&text) => self.replace(selected, &text, cx),
                Some(clip) if self.hands_on => cx.emit(FieldEvent::Clip(clip)),
                _ => {}
            },
            // Everything else is text, or belongs to the panel around the field.
            _ => return,
        }
        cx.stop_propagation();
    }

    fn at(&self, place: Point<Pixels>) -> usize {
        let at = match (&self.many, &self.shaped) {
            (Some(many), _) => many.rows.at(place, &self.text),
            (None, Some(line)) => line.closest_index_for_x(place.x - self.bounds.left()),
            (None, None) => 0,
        };
        writing::whole(&self.text, at)
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let at = self.at(ev.position);
        self.go(at, ev.modifiers.shift, cx);
        if ev.click_count == 2 {
            self.anchor = self.word_before(at);
            self.head = self.word_after(at);
        }
        cx.stop_propagation();
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.pressed_button == Some(MouseButton::Left) {
            let at = self.at(ev.position);
            self.go(at, true, cx);
        }
    }

    /// What an input method is still making is underlined.
    fn runs(&self, len: usize, font: Font, colour: u32) -> Vec<TextRun> {
        let run = |len: usize, marked: bool| TextRun {
            len,
            font: font.clone(),
            color: c(colour),
            background_color: None,
            underline: marked.then_some(UnderlineStyle { color: Some(c(colour)), thickness: px(1.), wavy: false }),
            strikethrough: None,
        };
        let runs = match &self.marked {
            Some(m) => vec![run(m.start, false), run(m.len(), true), run(len - m.end, false)],
            None => vec![run(len, false)],
        };
        runs.into_iter().filter(|r| r.len > 0).collect()
    }

    /// Behind the text: what is selected, and the cursor.
    fn paint_rows(&mut self, text: &TextLayout, window: &mut Window, cx: &mut Context<Self>) {
        let (head, selected, focused) = (self.head, self.selected(), self.focus.is_focused(window));
        let Some(many) = &mut self.many else { return };
        many.rows = Rows::of(text);
        if !focused {
            return;
        }
        let accent = c(theme(cx).accent);
        if !selected.is_empty() {
            many.rows.areas(selected).into_iter().for_each(|area| window.paint_quad(fill(area, accent.opacity(0.3))));
        }
        let cursor = many.rows.cursor(head);
        window.paint_quad(fill(cursor, accent));
        // From then on the wheel decides what is seen.
        if many.seen.replace(head) != Some(head) {
            bring(&many.scroll, cursor, px(0.), window, cx);
        }
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.bounds = bounds;
        let t = theme(cx);
        let (shown, colour) =
            if self.text.is_empty() { (self.hint.clone(), t.muted) } else { (self.text.clone().into(), t.text) };
        let font = if self.mono { mono_font(false, false, cx) } else { ui_font(window.text_style().font_weight) };
        let runs = self.runs(shown.len(), font, colour);
        let text_size = window.text_style().font_size.to_pixels(window.rem_size());
        let line = window.text_system().shape_line(shown, text_size, &runs, None);
        let x = |i: usize| if self.text.is_empty() { px(0.) } else { line.x_for_index(i) };
        // A long text moves left so that the cursor stays in sight.
        let shift = (x(self.head) - bounds.size.width + px(2.)).max(px(0.));
        self.bounds.origin.x -= shift;
        let left = bounds.left() - shift;
        let selected = self.selected();
        let focused = self.focus.is_focused(window);
        if !selected.is_empty() && focused {
            let area = Bounds::from_corners(
                point(left + x(selected.start), bounds.top()),
                point(left + x(selected.end), bounds.bottom()),
            );
            window.paint_quad(fill(area, c(t.accent).opacity(0.3)));
        }
        let _ = line.paint(point(left, bounds.top()), bounds.size.height, TextAlign::Left, None, window, cx);
        if focused {
            window.paint_quad(fill(
                Bounds::new(point(left + x(self.head), bounds.top()), size(px(1.5), bounds.size.height)),
                c(t.accent),
            ));
        }
        self.shaped = Some(line);
    }

    fn to_utf16(&self, at: usize) -> usize {
        self.text[..at].encode_utf16().count()
    }

    fn byte_at(&self, at: usize) -> usize {
        let mut units = 0;
        for (i, ch) in self.text.char_indices() {
            if units >= at {
                return i;
            }
            units += ch.len_utf16();
        }
        self.text.len()
    }

    fn range(&self, r: &Range<usize>) -> Range<usize> {
        self.byte_at(r.start)..self.byte_at(r.end)
    }
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let part = div()
            .id("field")
            .debug_selector(|| format!("field {}", self.name))
            .aria_label(self.name.clone())
            .aria_value(self.text.clone())
            .flex_1()
            .min_w_0()
            .track_focus(&self.focus)
            .cursor_text()
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move));
        let this = cx.entity();
        let Some(many) = &self.many else {
            let line = canvas(
                |_, _, _| (),
                move |bounds, (), window, cx| {
                    let focus = this.read(cx).focus.clone();
                    window.handle_input(&focus, ElementInputHandler::new(bounds, this.clone()), cx);
                    this.update(cx, |f, cx| f.paint(bounds, window, cx));
                },
            );
            return part.role(Role::TextInput).h(u(ROW)).overflow_hidden().child(line.size_full());
        };
        let t = theme(cx);
        let (shown, colour) =
            if self.text.is_empty() { (self.hint.clone(), t.muted) } else { (self.text.clone().into(), t.text) };
        let runs = self.runs(shown.len(), ui_font(Default::default()), colour);
        let text = StyledText::new(shown).with_runs(runs);
        let layout = text.layout().clone();
        let behind = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let focus = this.read(cx).focus.clone();
                window.handle_input(&focus, ElementInputHandler::new(bounds, this.clone()), cx);
                this.update(cx, |f, cx| f.paint_rows(&layout, window, cx));
            },
        );
        let whole = div().relative().w_full().min_h(u(ROW)).child(behind.absolute().inset_0()).child(text);
        let (role, rows) = if many.one_line { (Role::TextInput, WRAPPED) } else { (Role::MultilineTextInput, ROWS) };
        part.role(role)
            .max_h(u(ROW * rows as f32))
            .line_height(u(ROW))
            .overflow_y_scroll()
            .track_scroll(&many.scroll)
            .child(whole)
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range(&r);
        *actual = Some(self.to_utf16(range.start)..self.to_utf16(range.end));
        self.text.get(range).map(str::to_owned)
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let r = self.selected();
        Some(UTF16Selection { range: self.to_utf16(r.start)..self.to_utf16(r.end), reversed: self.head < self.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.to_utf16(r.start)..self.to_utf16(r.end))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(&mut self, r: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        let range = r.map(|r| self.range(&r)).or(self.marked.clone()).unwrap_or(self.selected());
        self.replace(range, text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = r.map(|r| self.range(&r)).or(self.marked.clone()).unwrap_or(self.selected());
        let start = range.start;
        self.replace(range, text, cx);
        self.marked = (!text.is_empty()).then_some(start..self.head);
    }

    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range(&r);
        if let Some(many) = &self.many {
            return Some(many.rows.cursor(range.start));
        }
        let line = self.shaped.as_ref()?;
        let x = |i| self.bounds.left() + line.x_for_index(i);
        Some(Bounds::from_corners(point(x(range.start), bounds.top()), point(x(range.end), bounds.bottom())))
    }

    fn character_index_for_point(&mut self, at: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.to_utf16(self.at(at)))
    }
}
