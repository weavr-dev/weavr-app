//! Text of several rows, as it was drawn: which row a place in the text is in, and what stands at
//! a point.
use std::ops::Range;
use std::sync::Arc;

use gpui::{Bounds, Pixels, Point, TextLayout, WrappedLineLayout, point, px, size};
use weavr_app_model::writing::{before, whole};

#[derive(Default)]
pub struct Rows {
    rows: Vec<Row>,
    origin: Point<Pixels>,
    height: Pixels,
}

struct Row {
    line: Arc<WrappedLineLayout>,
    /// Where that line begins in the text; a long one stands in several rows.
    line_at: usize,
    of: Range<usize>,
    /// The line goes on in the next row: the end of this one is the beginning of that.
    goes_on: bool,
}

impl Row {
    fn x(&self, at: usize) -> Pixels {
        let x = |at: usize| self.line.unwrapped_layout.x_for_index(at.saturating_sub(self.line_at));
        x(at) - x(self.of.start)
    }

    fn end(&self, text: &str) -> usize {
        if self.goes_on { before(text, self.of.end).max(self.of.start) } else { self.of.end }
    }

    fn nearest(&self, x: Pixels, text: &str) -> usize {
        let line = &self.line.unwrapped_layout;
        let at = self.line_at + line.closest_index_for_x(x + line.x_for_index(self.of.start - self.line_at));
        whole(text, at.clamp(self.of.start, self.end(text)))
    }
}

impl Rows {
    /// After it was given its place in the window.
    pub fn of(text: &TextLayout) -> Rows {
        let mut rows = Vec::new();
        let mut line_at = 0;
        for line in text.line_layouts() {
            let inner = &line.unwrapped_layout;
            let turns = line.wrap_boundaries().iter().map(|b| inner.runs[b.run_ix].glyphs[b.glyph_ix].index);
            let mut start = 0;
            for end in turns.chain([inner.len]) {
                let of = line_at + start..line_at + end;
                rows.push(Row { line: line.clone(), line_at, of, goes_on: end < inner.len });
                start = end;
            }
            line_at += inner.len + 1;
        }
        Rows { rows, origin: text.bounds().origin, height: text.line_height() }
    }

    fn row_of(&self, at: usize) -> usize {
        self.rows.partition_point(|row| row.of.start <= at).saturating_sub(1)
    }

    /// The cursor before the sign at `at`.
    pub fn cursor(&self, at: usize) -> Bounds<Pixels> {
        let n = self.row_of(at);
        let x = self.rows.get(n).map_or(px(0.), |row| row.x(at));
        Bounds::new(self.origin + point(x, self.height * n as f32), size(px(1.5), self.height))
    }

    /// The part of each row that is selected.
    pub fn areas(&self, selected: Range<usize>) -> Vec<Bounds<Pixels>> {
        let (first, last) = (self.row_of(selected.start), self.row_of(selected.end));
        let area = |(n, row): (usize, &Row)| {
            let left = if n == first { row.x(selected.start) } else { px(0.) };
            // The end of a line is selected too, also of an empty one.
            let right = if n == last { row.x(selected.end) } else { row.x(row.of.end) + self.height * 0.2 };
            Bounds::new(self.origin + point(left, self.height * n as f32), size(right - left, self.height))
        };
        self.rows.iter().enumerate().take(last + 1).skip(first).map(area).collect()
    }

    pub fn at(&self, place: Point<Pixels>, text: &str) -> usize {
        let from_top = ((place.y - self.origin.y) / self.height).floor().max(0.) as usize;
        let row = self.rows.get(from_top.min(self.rows.len().saturating_sub(1)));
        row.map_or(0, |row| row.nearest(place.x - self.origin.x, text))
    }

    /// The same place one row up or down, `x` from the left; nothing beyond the last one.
    pub fn beside(&self, at: usize, down: bool, x: Pixels, text: &str) -> Option<usize> {
        let n = self.row_of(at);
        let row = if down { n + 1 } else { n.checked_sub(1)? };
        self.rows.get(row).map(|row| row.nearest(x, text))
    }

    pub fn x(&self, at: usize) -> Pixels {
        self.cursor(at).origin.x - self.origin.x
    }

    /// Where the row of this place begins and ends.
    pub fn ends(&self, at: usize, text: &str) -> (usize, usize) {
        self.rows.get(self.row_of(at)).map_or((0, text.len()), |row| (row.of.start, row.end(text)))
    }
}
