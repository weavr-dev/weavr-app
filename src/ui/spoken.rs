//! The terminal for a screen reader: its rows as text with the cursor in it, and new rows told
//! once the screen stands still. Built only while a program asks Windows for it.
use std::time::Duration;

use gpui::accesskit::{Node, TextDirection, TextPosition, TextSelection};
use gpui::{A11ySubtreeBuilder, Context, Role, SharedString, Window};
use weavr_app_model::spoken::{Line, Still, news};

use super::style::t;
use super::terminal::TerminalView;

/// Nothing is told while a program draws; an agent at work does so several times a second.
pub const STILL: Duration = Duration::from_millis(700);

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
        let lines: Vec<Line> = (0..rows).map(|row| Line::of(letters(row, cols), keep(row))).collect();
        let end = |row: usize| lines.get(row).map_or(0, |line| line.lengths.len().saturating_sub(1));
        let cursor = cursor.map(|(row, letter)| (row, letter.min(end(row))));
        Spoken { lines, cursor }
    }

    fn still(&self) -> Still {
        let rows = self.lines.iter().map(|line| line.text.trim_end().to_owned()).collect();
        Still { rows, cursor: self.cursor.map_or(0, |(row, _)| row) }
    }

    /// Puts the rows below the terminal's own node.
    pub fn build(self, tree: &mut A11ySubtreeBuilder) {
        let last = self.lines.len().saturating_sub(1);
        let (row, character_index) = self.cursor.unwrap_or((last, 0));
        let caret = TextPosition { node: tree.synthetic_node_id(("row", row)), character_index };
        for (at, line) in self.lines.into_iter().enumerate() {
            let id = tree.synthetic_node_id(("row", at));
            let mut node = Node::new(Role::TextRun);
            node.set_value(line.text);
            node.set_character_lengths(line.lengths);
            node.set_word_starts(line.words);
            node.set_text_direction(TextDirection::LeftToRight);
            tree.push_child(id, node);
        }
        tree.parent_node().set_text_selection(TextSelection { anchor: caret, focus: caret });
    }
}

impl TerminalView {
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
            self.told = Told::default();
            return cx.notify();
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
