//! "Find in this terminal": the places of a text in what the app keeps of the terminal, its
//! screen and its history. The rules are those of Weavr's terminal interface.

use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

/// New output is searched at most this often.
pub const AGAIN_AFTER: Duration = Duration::from_millis(200);

/// A row, counted from the first one the terminal had since the search began, and a column.
type Place = (usize, u16);

/// The first and the last cell of a match.
type Hit = RangeInclusive<Place>;

/// A row's text as it is compared.
struct Row {
    text: String,
    /// The column of each character, unless every column has one.
    cols: Option<Vec<u16>>,
    /// The next row goes on with it: the terminal broke the line only because it was full.
    goes_on: bool,
}

impl Row {
    fn read(screen: &vt100::Screen, row: u16, cols: u16, text: &str) -> Row {
        let beyond = (cols..).map_while(|c| screen.cell(row, c));
        let hidden = beyond.into_iter().any(vt100::Cell::has_contents);
        let goes_on = screen.row_wrapped(row) && !hidden;
        if text.is_ascii() {
            return Row { text: text.to_ascii_lowercase(), cols: None, goes_on };
        }
        let mut row_text = String::new();
        let mut places = Vec::new();
        let mut blanks = 0;
        for col in 0..cols {
            let Some(cell) = screen.cell(row, col) else {
                break;
            };
            if cell.is_wide_continuation() {
                continue;
            }
            if !cell.has_contents() {
                blanks += 1;
                continue;
            }
            for blank in (1..=blanks).rev() {
                row_text.push(' ');
                places.push(col - blank);
            }
            blanks = 0;
            for c in cell.contents().chars() {
                row_text.push(fold(c));
                places.push(col);
            }
        }
        Row { text: row_text, cols: Some(places), goes_on }
    }

    /// The column of the character at byte `at` of the text.
    fn col(&self, at: usize) -> u16 {
        let Some(cols) = &self.cols else {
            return u16::try_from(at).unwrap_or(u16::MAX);
        };
        let before = self.text.char_indices().take_while(|(i, _)| *i < at);
        cols.get(before.count()).copied().unwrap_or_default()
    }
}

/// `c` without its case. One character stays one, so that places stay right; the four Turkish
/// letters i are one letter, since "IŞIK" and "ışık" are the same word.
fn fold(c: char) -> char {
    match c {
        'İ' | 'ı' | 'I' => 'i',
        c => c.to_lowercase().next().unwrap_or(c),
    }
}

/// Every row of `screen` and its history, the oldest first. The view stays where it is.
fn read(screen: &mut vt100::Screen) -> Vec<Row> {
    let was = screen.scrollback();
    let (page, cols) = screen.size();
    let (page, cols) = (page.get(), cols.get());
    let mut above = screen.scrollback_len();
    let mut rows = Vec::with_capacity(above + usize::from(page));
    loop {
        screen.set_scrollback(above);
        let take = match above {
            0 => page,
            n => u16::try_from(n).map_or(page, |n| n.min(page)),
        };
        let texts = (0..take).zip(screen.rows(0, cols));
        rows.extend(texts.map(|(row, text)| Row::read(screen, row, cols, &text)));
        if above == 0 {
            break;
        }
        above -= usize::from(take);
    }
    screen.set_scrollback(was);
    rows
}

/// Where `wanted` stands in `rows`, the first of which is number `base`; the oldest first.
fn search(rows: &[Row], base: usize, wanted: &str) -> Vec<Hit> {
    let wanted: String = wanted.chars().map(fold).collect();
    let last = wanted.chars().next_back().map_or(0, char::len_utf8);
    let mut hits = Vec::new();
    if wanted.is_empty() {
        return hits;
    }
    let mut first = 0;
    for line in rows.split_inclusive(|row| !row.goes_on) {
        let joined: String;
        let text = match line {
            [row] => &row.text,
            _ => {
                joined = line.iter().map(|row| row.text.as_str()).collect();
                &joined
            }
        };
        let place = |mut at: usize| {
            for (i, row) in line.iter().enumerate() {
                if at < row.text.len() {
                    return (base + first + i, row.col(at));
                }
                at -= row.text.len();
            }
            (base + first, 0)
        };
        let found = text.match_indices(wanted.as_str());
        hits.extend(found.map(|(at, _)| place(at)..=place(at + wanted.len() - last)));
        first += line.len();
    }
    hits
}

pub struct Find {
    text: String,
    rows: Vec<Row>,
    hits: Vec<Hit>,
    /// The match in use.
    at: Option<usize>,
    /// Rows that fell off the top of the history since the search began.
    base: usize,
    /// The lowest row that was in sight when it began: what is above it is found first.
    from: usize,
    /// What was read, and when.
    read: (Seen, Instant),
    /// There is new output since then.
    pub stale: bool,
}

/// Rows, columns, and whether it is the screen that full-screen programs use.
type Seen = (u16, u16, bool);

fn seen(screen: &vt100::Screen) -> Seen {
    let (rows, cols) = screen.size();
    (rows.get(), cols.get(), screen.alternate_screen())
}

/// Cells of one row that belong to a match.
pub struct Lit {
    pub row: u16,
    pub from: u16,
    /// The last one.
    pub to: u16,
    /// It is the match in use.
    pub used: bool,
}

impl Find {
    /// `base` counts the rows that fell off the top of the history up to now.
    pub fn new(screen: &mut vt100::Screen, base: usize, now: Instant) -> Find {
        let top = screen.scrollback_len() - screen.scrollback();
        let page = usize::from(screen.size().0.get());
        Find {
            text: String::new(),
            rows: read(screen),
            hits: Vec::new(),
            at: None,
            base,
            from: base + top + page - 1,
            read: (seen(screen), now),
            stale: false,
        }
    }

    pub fn set(&mut self, text: &str, screen: &mut vt100::Screen) {
        self.text = text.to_owned();
        self.look((self.from, u16::MAX));
        self.show(screen);
    }

    /// Whether the terminal has another size or another screen than the one that was read.
    pub fn is_another(&self, screen: &vt100::Screen) -> bool {
        self.read.0 != seen(screen)
    }

    /// When new output may be searched.
    pub fn due(&self) -> Instant {
        self.read.1 + AGAIN_AFTER
    }

    /// Reads the terminal again; the match in use stays, or the next older one takes over.
    pub fn read_again(&mut self, screen: &mut vt100::Screen, base: usize, now: Instant) {
        let another = self.is_another(screen);
        self.rows = read(screen);
        self.base = base;
        self.read = (seen(screen), now);
        self.stale = false;
        let was = self.current().map(|hit| *hit.start());
        self.look(was.unwrap_or((self.from, u16::MAX)));
        if another {
            self.show(screen);
        }
    }

    /// Looks for the text; the match at `near`, or the one before it, becomes the one in use.
    fn look(&mut self, near: Place) {
        self.hits = search(&self.rows, self.base, &self.text);
        let up_to = self.hits.partition_point(|hit| *hit.start() <= near);
        self.at = (!self.hits.is_empty()).then(|| up_to.saturating_sub(1));
    }

    fn current(&self) -> Option<&Hit> {
        self.hits.get(self.at?)
    }

    /// The next older match, or the next newer one; past the end it begins again.
    pub fn step(&mut self, older: bool, screen: &mut vt100::Screen) {
        let count = self.hits.len();
        self.at = self.at.map(|at| match older {
            true => (at + count - 1) % count.max(1),
            false => (at + 1) % count.max(1),
        });
        self.show(screen);
    }

    /// Scrolls to the match in use unless it is in sight.
    fn show(&self, screen: &mut vt100::Screen) {
        let Some(hit) = self.current() else { return };
        let history = screen.scrollback_len();
        let first = hit.start().0.saturating_sub(self.base);
        let last = hit.end().0.saturating_sub(self.base);
        let high = usize::from(screen.size().0.get());
        let top = history - screen.scrollback();
        if first < top || last >= top + high {
            screen.set_scrollback((history + high / 3).saturating_sub(first));
        }
    }

    /// `3 of 17`, counted from the newest; `None` if there is no match.
    pub fn number(&self) -> Option<(usize, usize)> {
        Some((self.hits.len() - self.at?, self.hits.len()))
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The matches in sight, row by row.
    pub fn lit(&self, screen: &vt100::Screen) -> Vec<Lit> {
        let (rows, cols) = screen.size();
        let top = self.base + screen.scrollback_len() - screen.scrollback();
        let below = top + usize::from(rows.get());
        let before = self.hits.partition_point(|hit| hit.end().0 < top);
        let mut out = Vec::new();
        for (i, hit) in self.hits.iter().enumerate().skip(before).take_while(|(_, hit)| hit.start().0 < below) {
            for place in top.max(hit.start().0)..below.min(hit.end().0 + 1) {
                let row = u16::try_from(place - top).unwrap_or_default();
                let from = if place == hit.start().0 { hit.start().1 } else { 0 };
                let end = if place == hit.end().0 { hit.end().1 } else { cols.get() - 1 };
                let wide = screen.cell(row, end).is_some_and(vt100::Cell::is_wide);
                out.push(Lit { row, from, to: end + u16::from(wide), used: self.at == Some(i) });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::link::{Screen, cells};

    fn parser(cols: u16, rows: u16, history: usize) -> vt100::Parser {
        vt100::Parser::new(cells(rows), cells(cols), history)
    }

    fn places(cols: u16, output: &str, wanted: &str) -> Vec<(Place, Place)> {
        let mut parser = parser(cols, 4, 100);
        parser.process(output.as_bytes());
        let rows = read(parser.screen_mut());
        let hits = search(&rows, 0, wanted).into_iter();
        hits.map(Hit::into_inner).collect()
    }

    #[test]
    fn text_is_found_in_the_history_whatever_its_case() {
        let output = "Error one\r\n2\r\n3\r\nan ERROR and an error\r\n5\r\n6\r\n7\r\n8";
        let found = [((0, 0), (0, 4)), ((3, 3), (3, 7)), ((3, 16), (3, 20))];
        assert_eq!(places(40, output, "eRRor"), found);
        assert_eq!(places(40, output, ""), []);
        assert_eq!(places(40, output, "missing"), []);
    }

    #[test]
    fn turkish_letters_and_wide_ones_keep_their_columns() {
        for (output, wanted) in [("IŞIK açık", "ışık"), ("ışık açık", "IŞIK")] {
            assert_eq!(places(40, output, wanted), [((0, 0), (0, 3))], "{output}");
        }
        assert_eq!(places(40, "İİİ son", "SON"), [((0, 4), (0, 6))]);
        assert_eq!(places(40, "日本 x日y", "日y"), [((0, 6), (0, 8))]);
        assert_eq!(places(40, "ş\x1b[10Gson", "son"), [((0, 9), (0, 11))]);
    }

    #[test]
    fn a_match_broken_over_full_rows_is_found() {
        let output = "0123456789abcdefghij\r\nz";
        assert_eq!(places(10, output, "89AB"), [((0, 8), (1, 1))]);
        assert_eq!(places(10, "0123456789\r\nabc", "89ab"), [], "two lines");
    }

    /// A terminal that printed a hundred lines, every tenth an `Error`, and a search in it.
    fn searched(wanted: &str) -> (std::sync::Arc<Screen>, Find) {
        let screen = Screen::new();
        *screen.parser() = parser(80, 22, 200);
        screen.feed(
            (0..100).map(|i| format!("{} {i}\r\n", if i % 10 == 0 { "Error" } else { "line" })).collect::<String>().as_bytes(),
        );
        screen.follow(true);
        let mut find = Find::new(screen.parser().screen_mut(), screen.gone(), Instant::now());
        find.set(wanted, screen.parser().screen_mut());
        (screen, find)
    }

    /// The text of the match in use, as it stands on the screen.
    fn used(screen: &Screen, find: &Find) -> String {
        let parser = screen.parser();
        let screen = parser.screen();
        let lit = find.lit(screen).into_iter().filter(|lit| lit.used);
        lit.map(|l| screen.contents_between(l.row, l.from, l.row, 80).trim_end().to_owned()).collect()
    }

    #[test]
    fn the_newest_comes_first_and_every_one_is_brought_in_sight() {
        let (screen, mut find) = searched("error");
        assert_eq!((find.number(), used(&screen, &find).as_str()), (Some((1, 10)), "Error 90"));
        for n in (0..9).rev() {
            find.step(true, screen.parser().screen_mut());
            assert_eq!(used(&screen, &find), format!("Error {}", n * 10));
        }
        assert_eq!(find.number(), Some((10, 10)));
        find.step(true, screen.parser().screen_mut());
        assert_eq!(find.number(), Some((1, 10)), "round");
        find.step(false, screen.parser().screen_mut());
        assert_eq!(used(&screen, &find), "Error 0");
    }

    /// Also when the history is full and its oldest rows fall off with every new one.
    #[test]
    fn output_does_not_take_the_match_away() {
        let (screen, mut find) = searched("error 90");
        for i in 0..160 {
            screen.feed(format!("more {i}\r\n").as_bytes());
            if i % 7 == 0 {
                find.read_again(screen.parser().screen_mut(), screen.gone(), Instant::now());
            }
            if i % 7 == 0 || i < 50 {
                assert_eq!(used(&screen, &find), "Error 90", "after {i}");
            }
        }
        assert!(screen.gone() > 0, "some fell off");
    }

    #[test]
    fn another_size_is_searched_again() {
        let (screen, mut find) = searched("error 1");
        screen.parser().screen_mut().set_size(cells(8), cells(60));
        assert!(find.is_another(screen.parser().screen()));
        find.read_again(screen.parser().screen_mut(), screen.gone(), Instant::now());
        assert_eq!(used(&screen, &find), "Error 10");
        assert!(!find.is_another(screen.parser().screen()));
    }
}
