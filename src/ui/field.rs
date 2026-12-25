//! One line of text to type into: letters, dead keys and input methods, selection, clipboard.
use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Render, Role, ShapedLine, SharedString, TextAlign,
    TextRun, UTF16Selection, UnderlineStyle, Window, canvas, div, fill, point, prelude::*, px, size,
};
use weavr_app_model::mac::{MAC, in_a_line};

use super::keys::with_cmd;
use super::style::{c, mono_font, theme, u, ui_font};

pub enum FieldEvent {
    Changed,
}

pub struct Field {
    pub focus: FocusHandle,
    /// What a screen reader calls it.
    pub name: SharedString,
    /// Shown while nothing is in it.
    pub hint: SharedString,
    mono: bool,
    text: String,
    /// Where the selection began and where the cursor is, in bytes.
    anchor: usize,
    head: usize,
    marked: Option<Range<usize>>,
    shaped: Option<ShapedLine>,
    bounds: Bounds<Pixels>,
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
            text: text.to_owned(),
            anchor: 0,
            head: text.len(),
            marked: None,
            shaped: None,
            bounds: Bounds::default(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.anchor = 0;
        self.go(self.text.len(), true, cx);
    }

    pub fn set(&mut self, text: &str, cx: &mut Context<Self>) {
        self.text = text.to_owned();
        self.anchor = text.len();
        self.head = text.len();
        self.marked = None;
        cx.emit(FieldEvent::Changed);
        cx.notify();
    }

    fn selected(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    fn before(&self, at: usize) -> usize {
        self.text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn after(&self, at: usize) -> usize {
        self.text[at..].chars().next().map_or(at, |ch| at + ch.len_utf8())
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
        cx.notify();
    }

    fn replace(&mut self, range: Range<usize>, with: &str, cx: &mut Context<Self>) {
        // One line only.
        let with = with.replace(['\r', '\n', '\t'], " ");
        self.text.replace_range(range.clone(), &with);
        self.head = range.start + with.len();
        self.anchor = self.head;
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
            ("home", _) => self.go(0, m.shift, cx),
            ("end", _) => self.go(self.text.len(), m.shift, cx),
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
            ("v", true) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    self.replace(selected, &text, cx);
                }
            }
            // Everything else is text, or belongs to the panel around the field.
            _ => return,
        }
        cx.stop_propagation();
    }

    fn at(&self, x: Pixels) -> usize {
        self.shaped.as_ref().filter(|_| !self.text.is_empty()).map_or(0, |l| l.closest_index_for_x(x - self.bounds.left()))
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let at = self.at(ev.position.x);
        self.go(at, ev.modifiers.shift, cx);
        if ev.click_count == 2 {
            self.anchor = self.word_before(at);
            self.head = self.word_after(at);
        }
        cx.stop_propagation();
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.pressed_button == Some(MouseButton::Left) {
            let at = self.at(ev.position.x);
            self.go(at, true, cx);
        }
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.bounds = bounds;
        let t = theme(cx);
        let (shown, colour) =
            if self.text.is_empty() { (self.hint.clone(), t.muted) } else { (self.text.clone().into(), t.text) };
        let font = if self.mono { mono_font(false, false) } else { ui_font(window.text_style().font_weight) };
        let run = |len: usize, marked: bool| TextRun {
            len,
            font: font.clone(),
            color: c(colour),
            background_color: None,
            underline: marked.then_some(UnderlineStyle { color: Some(c(colour)), thickness: px(1.), wavy: false }),
            strikethrough: None,
        };
        let runs: Vec<TextRun> = match &self.marked {
            Some(m) => vec![run(m.start, false), run(m.len(), true), run(shown.len() - m.end, false)],
            None => vec![run(shown.len(), false)],
        };
        let runs: Vec<TextRun> = runs.into_iter().filter(|r| r.len > 0).collect();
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
        let this = cx.entity();
        div()
            .id("field")
            .role(Role::TextInput)
            .aria_label(self.name.clone())
            .aria_value(self.text.clone())
            .flex_1()
            .min_w_0()
            .h(u(20.))
            .overflow_hidden()
            .track_focus(&self.focus)
            .cursor_text()
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        let focus = this.read(cx).focus.clone();
                        window.handle_input(&focus, ElementInputHandler::new(bounds, this.clone()), cx);
                        this.update(cx, |f, cx| f.paint(bounds, window, cx));
                    },
                )
                .size_full(),
            )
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
        let line = self.shaped.as_ref()?;
        let x = |i| self.bounds.left() + line.x_for_index(i);
        Some(Bounds::from_corners(point(x(range.start), bounds.top()), point(x(range.end), bounds.bottom())))
    }

    fn character_index_for_point(&mut self, at: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.to_utf16(self.at(at.x)))
    }
}
