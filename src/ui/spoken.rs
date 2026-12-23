//! The terminal for a screen reader: its rows as text with the cursor in it, and new rows told
//! once the screen stands still. Built only while a program asks Windows for it.
use std::num::NonZeroU16;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::accesskit::{Node, TextDirection, TextPosition, TextSelection};
use gpui::{A11ySubtreeBuilder, Context, Role, SharedString, Window};
use weavr_app_model::spoken::{Line, Still, news};

use super::style::t;
use super::terminal::TerminalView;

/// Nothing is told while a program draws; an agent at work does so several times a second.
pub const STILL: Duration = Duration::from_millis(700);

/// Output is read for who listens at most so often: reading a screen costs as much as drawing it,
/// and many programs listen that never ask for the text.
const READ_EVERY: Duration = Duration::from_millis(250);
/// The same for a terminal without the keyboard.
const READ_BESIDE: Duration = Duration::from_secs(1);

/// The rows as they were read last.
pub struct Reading {
    /// The text itself, what of it is in sight, and whether the keyboard is there.
    version: usize,
    view: (usize, (NonZeroU16, NonZeroU16), bool),
    at: Instant,
    rows: Rc<Rows>,
    /// Reads it again if no frame came by itself.
    soon: Option<gpui::Task<()>>,
}

/// Made for the tree.
pub struct Rows {
    nodes: Vec<Node>,
    caret: (usize, usize),
}

impl Rows {
    /// Puts them below the terminal's own node.
    pub fn build(&self, tree: &mut A11ySubtreeBuilder) {
        let (row, character_index) = self.caret;
        let caret = TextPosition { node: tree.synthetic_node_id(("row", row)), character_index };
        for (at, node) in self.nodes.iter().enumerate() {
            let id = tree.synthetic_node_id(("row", at));
            tree.push_child(id, node.clone());
        }
        tree.parent_node().set_text_selection(TextSelection { anchor: caret, focus: caret });
    }
}

/// What the terminal that has the keyboard has told.
#[derive(Default)]
pub struct Told {
    /// The screen when it last stood still; `None` before the keyboard came here.
    seen: Option<Still>,
    pub text: SharedString,
    soon: Option<gpui::Task<()>>,
}

/// The rows of a screen, and where the cursor is in them.
pub struct Spoken {
    lines: Vec<Line>,
    cursor: Option<(usize, usize)>,
}

impl Spoken {
    pub fn of(screen: &vt100::Screen) -> Spoken {
        let (rows, cols) = (screen.size().0.get(), screen.size().1.get());
        // Further up in the history it is not in sight.
        let cursor = (screen.scrollback() == 0).then(|| screen.cursor_position());
        let letters = |row: u16, until: u16| {
            let cells = (0..until).filter_map(move |col| screen.cell(row, col));
            cells.filter(|cell| !cell.is_wide_continuation()).map(|cell| cell.contents())
        };
        let cursor = cursor.map(|(row, col)| (usize::from(row), letters(row, col).count()));
        // Programs that draw their own cursor leave the hidden one anywhere: no blanks up to that.
        let kept = cursor.filter(|_| !screen.hide_cursor());
        let keep = |row: u16| kept.filter(|(at, _)| *at == usize::from(row)).map_or(0, |(_, letter)| letter);
        let mut lines: Vec<Line> = (0..rows).map(|row| Line::of(letters(row, cols), keep(row))).collect();
        let end = |row: usize| lines.get(row).map_or(0, |line| line.lengths.len().saturating_sub(1));
        let cursor = cursor.map(|(row, letter)| (row, letter.min(end(row))));
        // What is empty below the text and the cursor is no row: it would cost in every frame.
        let text = lines.iter().rposition(|line| line.lengths.len() > 1).unwrap_or(0);
        lines.truncate(cursor.map_or(text, |(row, _)| row.max(text)) + 1);
        Spoken { lines, cursor }
    }

    fn still(&self) -> Still {
        let rows = self.lines.iter().map(|line| line.text.trim_end().to_owned()).collect();
        Still { rows, cursor: self.cursor.map_or(0, |(row, _)| row) }
    }

    fn rows(self) -> Rows {
        let caret = self.cursor.unwrap_or((self.lines.len().saturating_sub(1), 0));
        let node = |line: Line| {
            let mut node = Node::new(Role::TextRun);
            node.set_value(line.text);
            node.set_character_lengths(line.lengths);
            node.set_word_starts(line.words);
            node.set_text_direction(TextDirection::LeftToRight);
            node
        };
        Rows { nodes: self.lines.into_iter().map(node).collect(), caret }
    }
}

impl TerminalView {
    /// The rows for this frame, if anybody listens. A key's answer and another part of the history
    /// are read at once, also when the keyboard comes, other output when it is time.
    pub fn rows(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<Rc<Rows>> {
        if !window.is_a11y_active() {
            self.reading = None;
            return None;
        }
        let now = cx.background_executor().now();
        let version = self.version();
        let focused = self.focus.is_focused(window);
        let view = {
            let parser = self.screen();
            (parser.screen().scrollback(), parser.screen().size(), focused)
        };
        if let Some(reading) = &self.reading
            && reading.view == view
        {
            let every = if focused { READ_EVERY } else { READ_BESIDE };
            let left = every.saturating_sub(now.saturating_duration_since(reading.at));
            if reading.version == version {
                return Some(reading.rows.clone());
            }
            if !left.is_zero() && !self.answers(now) {
                self.read_later(left, cx);
                return self.reading.as_ref().map(|reading| reading.rows.clone());
            }
        }
        let rows = Rc::new(Spoken::of(self.screen().screen()).rows());
        self.reading = Some(Reading { version, view, at: now, rows: rows.clone(), soon: None });
        Some(rows)
    }

    fn read_later(&mut self, left: Duration, cx: &mut Context<Self>) {
        let Some(reading) = self.reading.as_mut().filter(|reading| reading.soon.is_none()) else { return };
        // A little later: while more output comes, a frame of its own is not needed.
        let wait = left + Duration::from_millis(50);
        reading.soon = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
    }

    /// Something was drawn, or the keyboard came here.
    pub fn tell_soon(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !window.is_a11y_active() {
            self.told = Told::default();
            return;
        }
        self.told.soon = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(STILL).await;
            let _ = this.update_in(cx, |this, window, cx| this.tell(window, cx));
        }));
    }

    fn tell(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !(self.focus.is_focused(window) && window.is_window_active()) {
            if !std::mem::take(&mut self.told).text.is_empty() {
                cx.notify();
            }
            return;
        }
        let spoken = Spoken::of(self.screen().screen());
        if spoken.cursor.is_none() {
            // The person reads further up; what is new is told when they come back.
            return;
        }
        let now = spoken.still();
        let Some(before) = self.told.seen.replace(now.clone()) else { return };
        let (rows, more) = news(&before, &now);
        if rows.is_empty() {
            return;
        }
        let mut text = rows.join("\n");
        if more {
            text = format!("{}\n{text}", t(cx, "pane.more_above"));
        }
        // The same words once more are news, too: only a change is told.
        if self.told.text.as_ref() == text {
            text.push(' ');
        }
        self.told.text = text.into();
        cx.notify();
    }
}
