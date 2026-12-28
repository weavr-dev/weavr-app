//! Lines of a terminal that somebody pinned (`marks-1`).
//!
//! A place is the number of its row and a fingerprint of the words there. The words are not kept:
//! they may be private, and what is shown of a place is read from the terminal at that moment.
//!
//! A row that left the screen upwards does not change any more. One on the screen can be drawn anew
//! elsewhere, so there it is looked for again, and a place whose words are not found is no place.

use std::hash::{BuildHasher, RandomState};
use std::time::{Duration, Instant};

use crate::earlier::{self, LENGTH};
use crate::link::Screen;

/// So many characters have to be the same where a narrower window does not show all of a row.
const BEGINNING: usize = 20;
/// A program clears the screen before it draws it again: so long a place may be without its words.
pub const LOST_AFTER: Duration = Duration::from_secs(2);

/// What a row is recognised by.
#[derive(Debug, Clone, Copy)]
struct Print {
    chars: usize,
    /// The columns they take.
    wide: usize,
    whole: u64,
    beginning: Option<u64>,
}

impl Print {
    fn of(words: &str, wide: usize, keys: &RandomState) -> Print {
        let chars = words.chars().count();
        let beginning = (chars >= BEGINNING).then(|| hash(words, BEGINNING, keys));
        Print { chars, wide, whole: hash(words, chars, keys), beginning }
    }

    /// Whether `words` are these, or begin with them, or are as much of them as `cols` have room for.
    fn is(&self, words: &str, cols: usize, keys: &RandomState) -> bool {
        let chars = words.chars().count();
        if chars >= self.chars {
            return hash(words, self.chars, keys) == self.whole;
        }
        self.wide > cols && chars >= BEGINNING && self.beginning == Some(hash(words, BEGINNING, keys))
    }
}

fn hash(words: &str, chars: usize, keys: &RandomState) -> u64 {
    keys.hash_one(words.chars().take(chars).collect::<String>())
}

#[derive(Debug, Clone)]
struct Place {
    /// Counted from the first one the terminal ever had ([`Screen::gone`]).
    row: usize,
    print: Print,
    /// Since when its words are not there.
    lost: Option<Instant>,
}

impl Place {
    /// Whether its words are there, at its row or at the one where they stand now.
    fn stands(&mut self, rows: &mut Rows<'_>, from: usize, keys: &RandomState) -> bool {
        let Some(row) = rows.find(self.print, self.row, from, keys) else { return false };
        self.row = row;
        self.lost = None;
        // As much of them as there is room for now.
        if self.print.wide > rows.cols {
            self.print = rows.print(row, keys);
        }
        true
    }
}

/// Whether something in it can be recognised.
pub fn has_words(text: &str) -> bool {
    text.contains(char::is_alphanumeric)
}

/// What a look saw of the terminal, for the next one.
#[derive(Debug)]
struct Seen {
    size: (usize, usize),
    oldest: usize,
    top: usize,
}

/// The history and the screen as one list of rows. The view is put back where it was at the end.
struct Rows<'a> {
    screen: &'a mut vt100::Screen,
    was: usize,
    oldest: usize,
    /// The first row of the screen: only those above it are history.
    top: usize,
    page: usize,
    cols: usize,
}

impl Drop for Rows<'_> {
    fn drop(&mut self) {
        self.screen.set_scrollback(self.was);
    }
}

impl<'a> Rows<'a> {
    /// `None` while a program fills the screen: the history waits behind it, as it was.
    fn of(screen: &'a mut vt100::Screen, oldest: usize) -> Option<Rows<'a>> {
        if screen.alternate_screen() {
            return None;
        }
        let (was, (page, cols)) = (screen.scrollback(), screen.size());
        let top = oldest + screen.scrollback_len();
        Some(Rows { was, oldest, top, page: page.get().into(), cols: cols.get().into(), screen })
    }

    fn end(&self) -> usize {
        self.top + self.page
    }

    /// Scrolls `row` in sight, to the top if it can be there; its place on the page.
    fn bring(&mut self, row: usize) -> u16 {
        let up = self.top.saturating_sub(row);
        self.screen.set_scrollback(up);
        u16::try_from(row + up - self.top).unwrap_or(u16::MAX)
    }

    fn words(&mut self, row: usize) -> String {
        let at = self.bring(row);
        earlier::words(self.screen, at, 0)
    }

    fn print(&mut self, row: usize, keys: &RandomState) -> Print {
        let at = self.bring(row);
        let cells = (0..).map_while(|col| self.screen.cell(at, col));
        let wide = cells.enumerate().filter(|(_, cell)| cell.has_contents()).last().map_or(0, |(col, _)| col + 1);
        Print::of(&self.words(row), wide, keys)
    }

    /// Where the words of `print` stand now, which were at `row`: there, or in the only row nearby
    /// that has them. None above `from` can have changed.
    fn find(&mut self, print: Print, row: usize, from: usize, keys: &RandomState) -> Option<usize> {
        let (there, page, cols) = (self.oldest..self.end(), self.page, self.cols);
        let mut is = |row| print.is(&self.words(row), cols, keys);
        if there.contains(&row) && is(row) {
            return Some(row);
        }
        let near = row.saturating_sub(page).max(from).max(there.start)..(row + page + 1).min(there.end);
        let mut found = near.filter(|row| is(*row));
        found.next().filter(|_| found.next().is_none())
    }
}

/// The pinned places of one terminal. They are only here, and go with its view.
#[derive(Debug, Default)]
pub struct Marked {
    keys: RandomState,
    /// The newest is the last.
    pins: Vec<Place>,
    seen: Option<Seen>,
    read: Option<(usize, Instant)>,
}

impl Marked {
    /// The rows of the pinned places, the newest first.
    pub fn rows(&self) -> impl Iterator<Item = usize> {
        self.pins.iter().rev().filter(|pin| pin.lost.is_none()).map(|pin| pin.row)
    }

    /// Pins this row, or takes its pin away. One without words has nothing to be recognised by.
    pub fn turn_pin(&mut self, screen: &Screen, row: usize) {
        if let Some(at) = self.pins.iter().position(|pin| pin.row == row && pin.lost.is_none()) {
            self.pins.remove(at);
            return;
        }
        let mut parser = screen.parser();
        let Some(mut rows) = Rows::of(parser.screen_mut(), screen.gone()) else { return };
        if row >= rows.oldest && has_words(&rows.words(row)) {
            self.pins.push(Place { row, print: rows.print(row, &self.keys), lost: None });
        }
    }

    /// The terminal was laid out anew. The next look is not sooner because of that.
    pub fn again(&mut self) {
        self.read = self.read.map(|(_, at)| (usize::MAX, at));
    }

    /// When the places are to be looked at again; `None` while nothing changed, or there are none.
    pub fn due(&self, version: usize, now: Instant) -> Option<Instant> {
        (!self.pins.is_empty()).then(|| earlier::due(self.read, version, now)).flatten()
    }

    /// Looks whether the words of the places still stand there.
    pub fn look(&mut self, screen: &Screen, now: Instant) {
        let mut parser = screen.parser();
        self.read = Some((screen.version(), now));
        let Some(mut rows) = Rows::of(parser.screen_mut(), screen.gone()) else { return };
        let now_seen = Seen { size: (rows.page, rows.cols), oldest: rows.oldest, top: rows.top };
        let (above, room) = (rows.top - rows.oldest, rows.screen.scrollback_capacity());
        let was = self.seen.replace(now_seen);
        // Rows fell off although there was room: the history was thrown away.
        let cleared = was.as_ref().is_some_and(|was| rows.oldest > was.oldest) && above < room;
        // Of another size any row may have come back from the history.
        let from = was.filter(|was| was.size == (rows.page, rows.cols)).map_or(0, |was| was.top);
        self.pins.retain_mut(|place| {
            if place.row < rows.oldest {
                return false;
            }
            if place.lost.is_none() && place.row < from {
                return true;
            }
            if place.stands(&mut rows, from, &self.keys) {
                return true;
            }
            let since = *place.lost.get_or_insert(now);
            !cleared && now.saturating_duration_since(since) < LOST_AFTER
        });
        // Two that came to the same row are one, the newer. A lost one stands nowhere.
        let taken: Vec<_> = self.pins.iter().map(|place| place.lost.is_none().then_some(place.row)).collect();
        let mut at = 0;
        self.pins.retain(|place| {
            at += 1;
            place.lost.is_some() || !taken[at..].contains(&Some(place.row))
        });
    }

    /// The beginning of what stands at a place now.
    pub fn text(&self, screen: &Screen, row: usize) -> Option<String> {
        let place = self.pins.iter().find(|place| place.row == row && place.lost.is_none())?;
        let mut parser = screen.parser();
        let mut rows = Rows::of(parser.screen_mut(), screen.gone())?;
        let words = (row >= rows.oldest).then(|| rows.words(row))?;
        place.print.is(&words, rows.cols, &self.keys).then(|| words.chars().take(LENGTH).collect())
    }

    /// Scrolls so that this place is the first row in sight, or as near to it as the terminal goes.
    /// The row where its words stand now; `None`, and nothing moves, when they are not there any more.
    pub fn show(&mut self, screen: &Screen, row: usize) -> Option<usize> {
        let place = self.pins.iter_mut().find(|place| place.row == row && place.lost.is_none());
        let mut parser = screen.parser();
        let (place, mut rows) = place.zip(Rows::of(parser.screen_mut(), screen.gone()))?;
        place.stands(&mut rows, 0, &self.keys).then(|| {
            rows.was = rows.top.saturating_sub(place.row);
            place.row
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use std::sync::Arc;

    use super::*;
    use crate::last_screen;
    use crate::link::cells;

    fn lines(range: std::ops::Range<usize>) -> String {
        range.map(|n| format!("order {n} was sent\r\n")).collect()
    }

    /// A terminal with these lines, of which one is pinned.
    fn pinned(size: (u16, u16), history: usize, text: &str, words: &str) -> (Arc<Screen>, Marked) {
        let screen = Screen::sized(size.0, size.1, history);
        screen.feed(text.as_bytes());
        let mut marked = Marked::default();
        marked.turn_pin(&screen, row_of(&screen, words));
        assert_eq!(texts(&marked, &screen), [words]);
        (screen, marked)
    }

    fn all(screen: &Screen) -> Vec<String> {
        let mut parser = screen.parser();
        let mut rows = Rows::of(parser.screen_mut(), screen.gone()).unwrap();
        (rows.oldest..rows.end()).map(|row| rows.words(row)).collect()
    }

    fn row_of(screen: &Screen, words: &str) -> usize {
        screen.gone() + all(screen).iter().position(|row| row == words).unwrap()
    }

    fn texts(marked: &Marked, screen: &Screen) -> Vec<String> {
        marked.rows().map(|row| marked.text(screen, row).unwrap()).collect()
    }

    fn first_row(screen: &Screen) -> String {
        screen.parser().screen().rows(0, 200).next().unwrap().trim_end().to_owned()
    }

    #[test]
    fn a_pin_leads_to_its_row_until_that_falls_off() {
        let (screen, mut marked) =
            pinned((60, 12), 200, &(lines(0..5) + "error: no table refunds\r\n"), "error: no table refunds");
        let now = Instant::now();
        for round in 1..40 {
            screen.feed(lines(round * 10..round * 10 + 10).as_bytes());
            marked.look(&screen, now);
            let there = screen.gone() <= 5;
            assert_eq!(marked.rows().collect::<Vec<_>>(), if there { vec![5] } else { vec![] }, "round {round}");
            if there && screen.parser().screen().scrollback_len() > 5 {
                assert_eq!(marked.show(&screen, 5), Some(5));
                assert_eq!(first_row(&screen), "error: no table refunds");
                screen.parser().screen_mut().set_scrollback(0);
            }
        }
        assert!(screen.gone() > 100);
        assert_eq!(marked.show(&screen, 5), None);
    }

    #[test]
    fn a_second_time_takes_it_away() {
        let (screen, mut marked) = pinned((60, 12), 100, &lines(0..30), "order 7 was sent");
        marked.turn_pin(&screen, 9);
        assert_eq!(marked.rows().collect::<Vec<_>>(), [9, 7], "the newest first");
        marked.turn_pin(&screen, 7);
        assert_eq!(marked.rows().collect::<Vec<_>>(), [9]);
        assert_eq!(screen.parser().screen().scrollback(), 0, "the view stays");
    }

    #[test]
    fn the_words_are_not_kept() {
        let (_, marked) = pinned((60, 12), 100, "the word is swordfish\r\n", "the word is swordfish");
        let kept = format!("{marked:?}");
        assert!(kept.contains("Place") && !kept.contains("word"), "{kept}");
    }

    /// `marks-1` AC-4: the agent draws its screen anew and what is on it moves.
    #[test]
    fn ac_4_a_row_that_moved_on_the_screen_is_found_again() {
        let (screen, mut marked) = pinned((60, 12), 100, &(lines(0..20) + "three tests failed\r\n"), "three tests failed");
        let now = Instant::now();
        marked.look(&screen, now);
        let was = marked.rows().next().unwrap();
        screen.feed(("\x1b[H\x1b[J".to_owned() + &lines(50..53) + "three tests failed\r\nof 9\r\n" + &lines(0..30)).as_bytes());
        marked.look(&screen, now);
        assert_ne!(marked.rows().next().unwrap(), was);
        assert_eq!(texts(&marked, &screen), ["three tests failed"]);
    }

    /// The newer one is not there now, but may come back; it must not take the older one with it.
    #[test]
    fn a_place_that_moved_to_the_row_of_a_lost_one_stays() {
        let text = lines(0..20) + "three tests failed\r\nno table refunds\r\n";
        let (screen, mut marked) = pinned((60, 12), 100, &text, "three tests failed");
        marked.turn_pin(&screen, row_of(&screen, "no table refunds"));
        let now = Instant::now();
        marked.look(&screen, now);
        let newer = marked.rows().next().unwrap();
        let below = newer - screen.gone() - screen.parser().screen().scrollback_len();
        screen.feed(format!("\x1b[H\x1b[J{}three tests failed\r\n", "\r\n".repeat(below)).as_bytes());
        assert_eq!(row_of(&screen, "three tests failed"), newer);
        marked.look(&screen, now);
        assert_eq!(texts(&marked, &screen), ["three tests failed"]);
    }

    /// `marks-1` D-2: rather nowhere than at other words.
    #[test]
    fn words_that_stand_there_twice_are_no_place() {
        let (screen, mut marked) = pinned((60, 12), 100, &(lines(0..20) + "ok\r\n"), "ok");
        screen.feed("\x1b[H\x1b[Jok\r\n1\r\nok\r\n".as_bytes());
        marked.look(&screen, Instant::now());
        assert_eq!(marked.rows().count(), 0);
        assert_eq!(marked.show(&screen, 20), None);
    }

    /// `marks-1` AC-5.
    #[test]
    fn ac_5_a_screen_that_is_drawn_again_soon_has_its_places_again() {
        for (late, there) in [(false, 1), (true, 0)] {
            let text = lines(0..20) + "three tests failed\r\n";
            let (screen, mut marked) = pinned((60, 12), 100, &text, "three tests failed");
            let now = Instant::now();
            marked.look(&screen, now);
            screen.feed(b"\x1b[2J\x1b[H");
            marked.look(&screen, now);
            assert_eq!(marked.rows().count(), 0);
            if late {
                screen.feed(b"$ ");
                marked.look(&screen, now + LOST_AFTER);
            }
            screen.feed(("\x1b[H".to_owned() + &lines(12..20) + "three tests failed\r\n").as_bytes());
            marked.look(&screen, now + LOST_AFTER);
            assert_eq!(texts(&marked, &screen).len(), there, "late: {late}");
        }
    }

    #[test]
    fn ac_5_a_history_that_was_thrown_away_has_no_places() {
        for clear in ["\x1b[2J\x1b[3J\x1b[H", "\x1bc"] {
            let text = lines(0..40) + "three tests failed\r\n";
            let (screen, mut marked) = pinned((60, 12), 100, &text, "three tests failed");
            marked.turn_pin(&screen, 3);
            let now = Instant::now();
            marked.look(&screen, now);
            screen.feed(clear.as_bytes());
            marked.look(&screen, now);
            // At the row where they stood.
            screen.feed(b"\x1b[12;1H\x1b[Athree tests failed\r\n");
            assert!(all(&screen).contains(&"three tests failed".to_owned()));
            marked.look(&screen, now);
            assert_eq!(marked.rows().count(), 0, "{clear:?}");
        }
        // The rows on the screen stay where they are when only those above them go.
        let (screen, mut marked) = pinned((60, 12), 100, &lines(0..40), "order 35 was sent");
        marked.turn_pin(&screen, 3);
        marked.look(&screen, Instant::now());
        screen.feed(b"\x1b[3J");
        marked.look(&screen, Instant::now());
        assert_eq!(texts(&marked, &screen), ["order 35 was sent"]);
    }

    #[test]
    fn what_is_typed_behind_the_words_changes_nothing() {
        let (screen, mut marked) = pinned((60, 12), 100, "C:\\code\\shop>", "C:\\code\\shop>");
        screen.feed(b" npm test");
        marked.look(&screen, Instant::now());
        assert_eq!(texts(&marked, &screen), ["C:\\code\\shop> npm test"]);
    }

    /// `marks-1` AC-4. What a program does after it is what Windows does: it draws the screen anew,
    /// with its lines broken at the new width.
    #[test]
    fn ac_4_places_stand_at_their_words_in_a_window_of_another_size() {
        let long = "error: the table refunds of deniz and elif has no index";
        for (cols, rows) in [(30, 12), (90, 12), (60, 5), (60, 30), (25, 6), (100, 40)] {
            let (screen, mut marked) = pinned((60, 12), 100, &(lines(0..30) + long + "\r\nend\r\n"), long);
            marked.turn_pin(&screen, 4);
            let now = Instant::now();
            marked.look(&screen, now);
            screen.parser().set_size(cells(rows), cells(cols));
            marked.again();
            marked.look(&screen, now);
            let seen = |marked: &Marked| {
                let all = texts(marked, &screen);
                assert_eq!((all.len(), all[0].as_str()), (2, "order 4 was sent"), "{cols}x{rows}");
                assert!(all[1].starts_with(&long[..20]) && long.starts_with(all[1].as_str()), "{cols}x{rows}: {all:?}");
            };
            seen(&marked);
            let top = screen.gone() + screen.parser().screen().scrollback_len();
            screen.feed(("\x1b[H\x1b[J".to_owned() + &lines(top..30.max(top)) + long + "\r\nend\r\n").as_bytes());
            marked.look(&screen, now);
            seen(&marked);
            screen.feed(lines(40..90).as_bytes());
            marked.look(&screen, now);
            seen(&marked);
        }
    }

    /// Nobody draws it anew, so what a narrower window cut off does not come back.
    #[test]
    fn a_line_that_was_cut_off_keeps_its_place_in_a_wider_window() {
        let long = "error: the table refunds of deniz and elif has no index";
        let (screen, mut marked) = pinned((60, 12), 100, &(lines(0..30) + long), long);
        for cols in [30, 100] {
            screen.parser().set_size(cells(12), cells(cols));
            marked.look(&screen, Instant::now());
            assert_eq!(texts(&marked, &screen), [&long[..30]], "{cols}");
        }
    }

    #[test]
    fn a_history_that_was_laid_out_again_has_the_same_places() {
        let (screen, mut marked) = pinned((60, 12), 100, &lines(0..30), "order 7 was sent");
        marked.turn_pin(&screen, 28);
        marked.look(&screen, Instant::now());
        for rows in [6, 20] {
            last_screen::lay_out(&mut screen.parser(), cells(rows), 100);
            marked.look(&screen, Instant::now());
            assert_eq!(texts(&marked, &screen), ["order 28 was sent", "order 7 was sent"]);
        }
    }

    /// After output that did not reach this view its screen comes as a whole.
    #[test]
    fn a_page_that_came_without_what_was_before_it_has_no_wrong_places() {
        let (screen, mut marked) = pinned((60, 12), 100, &lines(0..30), "order 25 was sent");
        marked.turn_pin(&screen, 3);
        marked.look(&screen, Instant::now());
        screen.redraw(lines(70..80).as_bytes());
        marked.look(&screen, Instant::now());
        assert_eq!(texts(&marked, &screen), ["order 3 was sent"]);
    }

    /// `marks-1` AC-6.
    #[test]
    fn ac_6_a_program_that_fills_the_screen_has_none_and_takes_none() {
        let (screen, mut marked) = pinned((60, 12), 100, &lines(0..30), "order 28 was sent");
        let now = Instant::now();
        screen.feed(b"\x1b[?1049h\x1b[Hfull of words");
        marked.look(&screen, now);
        marked.turn_pin(&screen, 20);
        assert_eq!(marked.text(&screen, 28), None);
        assert_eq!(marked.show(&screen, 28), None);
        screen.feed(b"\x1b[?1049l");
        marked.look(&screen, now + 2 * LOST_AFTER);
        assert_eq!(texts(&marked, &screen), ["order 28 was sent"]);
    }

    #[test]
    fn places_are_looked_at_only_after_output_and_only_if_there_are_any() {
        let (screen, mut marked) = pinned((60, 12), 100, &lines(0..30), "order 28 was sent");
        let now = Instant::now();
        assert_eq!(Marked::default().due(screen.version(), now), None);
        marked.look(&screen, now);
        assert_eq!(marked.due(screen.version(), now), None);
        screen.feed(b"x");
        assert_eq!(marked.due(screen.version(), now), Some(now + earlier::AGAIN_AFTER));
        marked.look(&screen, now);
        marked.again();
        assert!(marked.due(screen.version(), now).is_some());
    }

    /// Whatever comes: a place stands at its words, and one in the history is never lost.
    #[test]
    fn places_and_words_agree_through_a_long_day() {
        let screen = Screen::sized(60, 24, 1_500);
        let (mut marked, mut now) = (Marked::default(), Instant::now());
        let mut dice = 7_u32;
        let mut roll = |sides: u32| {
            dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (dice >> 16) % sides
        };
        let mut settled: Vec<(usize, String)> = Vec::new();
        let mut drawn = 0;
        for round in 0..1_000 {
            match roll(12) {
                0 => screen.feed(format!("\x1b[H\x1b[J{}", lines(drawn..drawn + 9)).as_bytes()),
                1 => screen.parser().set_size(cells(12 + roll(20) as u16), cells(40 + roll(40) as u16)),
                _ => screen.feed(lines(drawn..drawn + 1 + roll(9) as usize).as_bytes()),
            }
            drawn += 10;
            screen.changed();
            if roll(4) == 0 {
                let above = screen.parser().screen().scrollback_len();
                let row = screen.gone() + roll(above as u32 + 12) as usize;
                let words = Rows::of(screen.parser().screen_mut(), screen.gone()).unwrap().words(row);
                if !words.is_empty() && !marked.rows().any(|pin| pin == row) {
                    marked.turn_pin(&screen, row);
                    if row + 40 < screen.gone() + above {
                        settled.push((row, words));
                    }
                }
            }
            now += Duration::from_millis(500);
            marked.look(&screen, now);
            settled.retain(|(row, _)| *row >= screen.gone());
            for (row, words) in &settled {
                assert_eq!(marked.text(&screen, *row).as_ref(), Some(words), "round {round}");
            }
            for row in marked.rows() {
                assert!(marked.text(&screen, row).is_some(), "round {round}: a mark without its words");
            }
        }
        assert!(screen.gone() > 1_000 && settled.len() > 20, "{} {}", screen.gone(), settled.len());
    }
}
