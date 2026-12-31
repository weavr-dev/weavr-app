//! The last prompts a person sent to the agent in a terminal, found in what the app keeps of that
//! terminal, so that somebody can go back to one. They are only read: nothing is written anywhere.
//!
//! An agent draws a sent prompt behind the sign of its input row but paints it, and paints neither
//! the input row, nor what is typed there and not sent, nor what the agent quotes. An agent that
//! uses the screen of full-screen programs leaves no history, so there is nothing to find.
//!
//! A row of the history takes the memory of the whole width once it was read, as one does that
//! somebody scrolled to. So the prompts are taken from the screen, while they are on it, and a row
//! of the history is read only if it was not on the screen at an earlier reading.

use std::time::{Duration, Instant};

use weavr_types::Provider;

use crate::link::Screen;

/// So much of a prompt is shown.
pub const LENGTH: usize = 200;
/// New output is looked through at most this often.
pub const AGAIN_AFTER: Duration = Duration::from_millis(500);
/// Rows of the history that one reading looks at. As many come with a terminal that is opened.
const REACH: usize = 1_000;
/// So far above its input row an agent still draws, so a prompt may yet come there.
const UNSETTLED: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    /// Its first row, counted from the first one the terminal ever had ([`Screen::gone`]).
    pub row: usize,
    /// The row below what was read of it.
    end: usize,
    /// Its beginning, on one line.
    pub text: String,
}

/// How an agent draws what was sent to it. The templates of the service say which sign the input
/// row begins with; a sent prompt has the same one, at the left edge.
#[derive(Clone, Copy)]
enum Look {
    /// The whole row has a background.
    Filled,
    /// The letters are bold and have a colour, and a line stands above the first row.
    Coloured,
    /// The sign is pale, below an empty row. Where the agent knows of enough colours, all these rows
    /// have a background; otherwise the words end at the next empty one.
    Pale,
}

impl Look {
    /// `None` for an agent that leaves no history or whose prompts nobody has looked at.
    fn of(agent: &str) -> Option<Look> {
        match Provider::ALL.into_iter().find(|tool| tool.name() == agent)? {
            Provider::ClaudeCode => Some(Look::Filled),
            Provider::Antigravity => Some(Look::Coloured),
            Provider::Codex => Some(Look::Pale),
            Provider::OpenCode => None,
        }
    }

    /// The paint of a sent prompt, which all its rows have at the left edge. Which colour it is
    /// depends on the agent's theme.
    fn paint(self, cell: &vt100::Cell) -> Option<vt100::Color> {
        let colour = match self {
            Look::Filled | Look::Pale => cell.bgcolor(),
            Look::Coloured if cell.bold() => cell.fgcolor(),
            Look::Coloured => return None,
        };
        (colour != vt100::Color::Default).then_some(colour)
    }

    fn is_sign(self, cell: &vt100::Cell) -> bool {
        match self {
            Look::Filled => matches!(cell.contents(), "❯" | ">"),
            Look::Coloured => cell.contents() == ">",
            Look::Pale => cell.contents() == "›",
        }
    }
}

/// The words of a row in sight from this column on, also those that a narrower window cuts off.
pub fn words(screen: &vt100::Screen, row: u16, from: u16) -> String {
    let mut text = String::new();
    for cell in (from..).map_while(|col| screen.cell(row, col)) {
        match cell.contents() {
            "" if cell.is_wide_continuation() => {}
            "" => text.push(' '),
            contents => text.push_str(contents),
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// When something that was read at that version and time is to be read again, `None` while the text
/// of the terminal is the one that was read.
pub fn due(read: Option<(usize, Instant)>, version: usize, now: Instant) -> Option<Instant> {
    match read {
        None => Some(now),
        Some((read, _)) if read == version => None,
        Some((_, at)) => Some(now.max(at + AGAIN_AFTER)),
    }
}

/// The history and the screen as one list of rows, numbered from the first the terminal ever had.
struct Rows<'a> {
    screen: &'a mut vt100::Screen,
    look: Look,
    /// The oldest row that is still there.
    oldest: usize,
    /// The first row of the screen: only those above it are history.
    top: usize,
    page: usize,
    /// None above this one is wanted.
    from: usize,
}

impl Rows<'_> {
    fn end(&self) -> usize {
        self.top + self.page
    }

    /// Scrolls `row` in sight unless it is there; its place on the page. Rows above the wanted ones
    /// stay out of sight.
    fn bring(&mut self, row: usize) -> u16 {
        let sight = self.top - self.screen.scrollback();
        let sight = if row >= self.top {
            self.top
        } else if row < sight {
            (row + 1).saturating_sub(self.page).max(self.from).min(row)
        } else if row >= sight + self.page {
            row
        } else {
            sight
        };
        self.screen.set_scrollback(self.top - sight);
        #[cfg(test)]
        tests::READ.with_borrow_mut(|read| read.extend(sight..self.top.min(sight + self.page)));
        u16::try_from(row - sight).unwrap_or_default()
    }

    /// The paint of `row`, if it is one of a sent prompt.
    fn paint(&mut self, row: usize) -> Option<vt100::Color> {
        let (at, look) = (self.bring(row), self.look);
        self.screen.cell(at, 0).and_then(|cell| look.paint(cell))
    }

    fn has_sign(&mut self, row: usize) -> bool {
        let (at, look) = (self.bring(row), self.look);
        self.screen.cell(at, 0).is_some_and(|cell| look.is_sign(cell))
    }

    fn begins(&mut self, row: usize) -> bool {
        let below_a_line = |rows: &mut Self| {
            let at = rows.bring(row - 1);
            rows.screen.cell(at, 0).is_some_and(|cell| cell.contents() == "─")
        };
        let below_an_empty_one = |rows: &mut Self| rows.paint(row - 1) == rows.paint(row) && rows.words(row - 1, 0).is_empty();
        self.has_sign(row)
            && match self.look {
                Look::Filled => self.paint(row).is_some(),
                Look::Coloured => self.paint(row).is_some() && (row == self.oldest || below_a_line(self)),
                Look::Pale => self.is_pale(row) && (row == self.oldest || below_an_empty_one(self)),
            }
    }

    fn is_pale(&mut self, row: usize) -> bool {
        let at = self.bring(row);
        self.screen.cell(at, 0).is_some_and(vt100::Cell::dim)
    }

    /// How many rows of the screen are settled: a prompt that is sent from now on stands below them.
    fn settled(&mut self) -> usize {
        let input = (self.top + 1..self.end()).rev().find(|row| {
            let line = self.bring(row - 1);
            let line = self.screen.cell(line, 0).is_some_and(|cell| cell.contents() == "─");
            line && self.has_sign(*row) && self.paint(*row).is_none()
        });
        input.map_or(0, |row| (row - self.top).saturating_sub(1 + UNSETTLED))
    }

    fn words(&mut self, row: usize, from: u16) -> String {
        let at = self.bring(row);
        words(self.screen, at, from)
    }

    /// The prompt whose first row is `first`, which [`Rows::begins`]; `None` for one that stands
    /// there twice.
    fn prompt(&mut self, first: usize) -> Option<Prompt> {
        let paint = self.paint(first);
        let mut text = self.words(first, 1);
        let mut end = first + 1;
        for row in first + 1..self.end() {
            if text.chars().count() >= LENGTH || self.paint(row) != paint {
                break;
            }
            let begins = self.has_sign(row);
            let more = self.words(row, u16::from(begins));
            if more.is_empty() && paint.is_none() {
                break;
            }
            if begins {
                // A window made narrower or wider leaves the row at its upper edge there twice,
                // broken at another place. Prompts that follow each other have a row between them.
                let same = text.starts_with(&more) || more.starts_with(&text);
                if same {
                    return None;
                }
                break;
            }
            if !more.is_empty() {
                text.push(' ');
                text.push_str(&more);
            }
            end = row + 1;
        }
        Some(Prompt { row: first, end, text: text.chars().take(LENGTH).collect() })
    }
}

/// What a reading saw of the terminal, for the next one.
#[derive(Clone)]
struct Seen {
    agent: String,
    size: (u16, u16),
    oldest: usize,
    top: usize,
    settled: usize,
}

/// The last prompts to the agent of one terminal.
#[derive(Clone, Default)]
pub struct Earlier {
    prompts: Vec<Prompt>,
    seen: Option<Seen>,
    /// Which text of the terminal was read ([`Screen::version`]), and when.
    read: Option<(usize, Instant)>,
}

impl Earlier {
    /// The oldest first.
    pub fn prompts(&self) -> &[Prompt] {
        &self.prompts
    }

    /// Nothing that was found counts any more. The next reading is not sooner because of that.
    pub fn again(&mut self) {
        let read = self.read.map(|(_, at)| (usize::MAX, at));
        *self = Earlier { read, ..Earlier::default() };
    }

    /// When the terminal is to be read again, `None` while its text is the one that was read.
    pub fn due(&self, version: usize, now: Instant) -> Option<Instant> {
        due(self.read, version, now)
    }

    /// Looks for the last `count` prompts to `agent` (the name people read). The view stays where
    /// it is. Of an agent that nobody can be read of, nothing is read.
    pub fn read(&mut self, screen: &Screen, agent: &str, count: usize, now: Instant) {
        let Some(look) = Look::of(agent) else {
            *self = Earlier::default();
            return;
        };
        let mut parser = screen.parser();
        self.read = Some((screen.version(), now));
        let oldest = screen.gone();
        let screen = parser.screen_mut();
        if screen.alternate_screen() {
            // The history waits behind it, as it was.
            return;
        }
        let (was, above, size) = (screen.scrollback(), screen.scrollback_len(), screen.size());
        let (size, top) = ((size.0.get(), size.1.get()), oldest + above);
        let mut rows = Rows { screen, look, oldest, top, page: size.0.into(), from: top };
        let reach = top.saturating_sub(REACH).max(oldest);
        // Rows fell off although there was room: the history was cleared.
        let cleared = |seen: &Seen| oldest > seen.oldest && above < rows.screen.scrollback_capacity();
        let same = |seen: &Seen| seen.agent == agent && seen.size == size && seen.top <= top && !cleared(seen);
        let from = match self.seen.take().filter(same) {
            Some(seen) => {
                let from = (seen.top + seen.settled).min(top).max(reach);
                self.keep(&mut rows, from, seen.top);
                from
            }
            None => {
                self.prompts.clear();
                reach
            }
        };
        rows.from = from;
        let mut found = Vec::new();
        for row in (from..rows.end()).rev() {
            if found.len() >= count {
                break;
            }
            if rows.begins(row) {
                found.extend(rows.prompt(row));
            }
        }
        self.prompts.extend(found.into_iter().rev());
        self.prompts.drain(..self.prompts.len().saturating_sub(count));
        self.seen = Some(Seen { agent: agent.to_owned(), size, oldest, top, settled: rows.settled() });
        screen.set_scrollback(was);
    }

    /// Keeps what is above the rows that are read now. A prompt that was on the screen, which began
    /// at `was`, is looked at once more: the agent may have drawn it anew before it left.
    fn keep(&mut self, rows: &mut Rows<'_>, from: usize, was: usize) {
        self.prompts.retain_mut(|prompt| {
            if prompt.row < rows.oldest || prompt.row >= from {
                return false;
            }
            if prompt.end <= was {
                return true;
            }
            rows.from = prompt.row;
            let now = rows.begins(prompt.row).then(|| rows.prompt(prompt.row)).flatten();
            now.map(|now| *prompt = now).is_some()
        });
    }

    /// The first row of the screen, if `prompt` stands where it was found. The view is as before.
    fn finds(&self, screen: &mut vt100::Screen, oldest: usize, prompt: &Prompt) -> Option<usize> {
        let look = Look::of(&self.seen.as_ref()?.agent)?;
        if screen.alternate_screen() || prompt.row < oldest {
            return None;
        }
        let (top, page) = (oldest + screen.scrollback_len(), usize::from(screen.size().0.get()));
        let was = screen.scrollback();
        let mut rows = Rows { screen, look, oldest, top, page, from: prompt.row };
        let there = prompt.row < rows.end()
            && rows.begins(prompt.row)
            && rows.prompt(prompt.row).is_some_and(|now| now.text == prompt.text);
        screen.set_scrollback(was);
        there.then_some(top)
    }

    /// Whether `prompt` stands where it was found.
    pub fn is_there(&self, screen: &Screen, prompt: &Prompt) -> bool {
        let mut parser = screen.parser();
        self.finds(parser.screen_mut(), screen.gone(), prompt).is_some()
    }

    /// Scrolls so that `prompt` is the first row in sight, or as near to it as the terminal goes.
    /// `false` when it is not there any more; then the next reading begins anew.
    pub fn show(&mut self, screen: &Screen, prompt: &Prompt) -> bool {
        let mut parser = screen.parser();
        let found = self.finds(parser.screen_mut(), screen.gone(), prompt);
        match found {
            Some(top) => parser.screen_mut().set_scrollback(top.saturating_sub(prompt.row)),
            None => *self = Earlier::default(),
        }
        found.is_some()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::link::cells;

    const CLAUDE: &str = "Claude Code";
    const AGY: &str = "Antigravity";
    const CODEX: &str = "Codex";

    fn screen(cols: u16, rows: u16, history: usize) -> std::sync::Arc<Screen> {
        Screen::sized(cols, rows, history)
    }

    /// What a first reading finds.
    fn found(screen: &Screen, agent: &str, count: usize) -> Vec<Prompt> {
        let mut earlier = Earlier::default();
        earlier.read(screen, agent, count, Instant::now());
        earlier.prompts
    }

    fn texts(prompts: &[Prompt]) -> Vec<&str> {
        prompts.iter().map(|prompt| prompt.text.as_str()).collect()
    }

    /// What stands at `row`, also when it is not in sight.
    fn text_at(screen: &Screen, row: usize) -> String {
        let row = row - screen.gone();
        let mut parser = screen.parser();
        let screen = parser.screen_mut();
        let above = screen.scrollback_len();
        screen.set_scrollback(above.saturating_sub(row));
        let text = screen.rows(0, 200).nth(row.saturating_sub(above)).unwrap();
        screen.set_scrollback(0);
        text.trim_end().to_owned()
    }

    /// A sent prompt as Claude Code draws it: every row painted up to the edge.
    fn claude(cols: usize, rows: &[&str]) -> String {
        let row = |(i, text): (usize, &&str)| {
            let sign = if i == 0 { "\x1b[38;2;168;168;168m❯ " } else { "  " };
            format!("\x1b[48;2;50;50;50m{sign}\x1b[38;2;255;255;255m{text:<0$}\x1b[m\r\n", cols - 2)
        };
        rows.iter().enumerate().map(row).chain(["\r\n".to_owned()]).collect()
    }

    /// The same from Antigravity: bold and blue, below a line.
    fn agy(rows: &[&str]) -> String {
        let row = |(i, text): (usize, &&str)| format!("\x1b[1;34m{} {text}\x1b[m\r\n", if i == 0 { ">" } else { " " });
        let line = format!("\x1b[90m{}\x1b[m\r\n", "─".repeat(30));
        [line].into_iter().chain(rows.iter().enumerate().map(row)).chain(["\r\n".to_owned()]).collect()
    }

    /// The same from Codex 0.180.0: a painted block with an empty row at its top and its bottom.
    fn codex(cols: usize, rows: &[&str]) -> String {
        let row = |(i, text): (usize, &&str)| {
            let sign = if i == 0 { "\x1b[2m› \x1b[22m" } else { "  " };
            format!("\x1b[38;5;255;48;5;238m{sign}{text:<0$}\x1b[m\r\n", cols - 2)
        };
        let edge = || "\x1b[38;5;255;48;5;238m\x1b[K\x1b[m\r\n".to_owned();
        [edge()].into_iter().chain(rows.iter().enumerate().map(row)).chain([edge(), "\r\n".to_owned()]).collect()
    }

    fn lines(count: usize) -> String {
        (1..=count).map(|n| format!("  {n}\r\n")).collect()
    }

    #[test]
    fn sent_prompts_are_found_and_nothing_that_looks_like_one() {
        let screen = screen(60, 12, 100);
        screen.feed("PS C:\\code\\shop> claude\r\n❯ npm start\r\n\r\n".as_bytes());
        screen.feed(claude(60, &["Add a cart to the shop"]).as_bytes());
        screen.feed(lines(20).as_bytes());
        // Quoted by the agent, at the edge and further in; then a menu.
        screen.feed("❯ npm test\r\n> a quote\r\n  \x1b[38;2;177;185;249m❯ npm start\x1b[m\r\n ❯ 1. Yes\r\n".as_bytes());
        // A line for the shell is none, a command for the agent is one: painted up to its end.
        screen.feed(claude(60, &["echo hello"]).replace('❯', "!").as_bytes());
        screen.feed(claude(12, &["/review 12"]).as_bytes());
        screen.feed("────\r\n❯ typed and not sent\r\n────".as_bytes());
        let found = found(&screen, CLAUDE, 5);
        assert_eq!(texts(&found), ["Add a cart to the shop", "/review 12"]);
        assert_eq!(found[0].row, 3);
        assert_eq!(text_at(&screen, found[1].row), "❯ /review 12");
    }

    #[test]
    fn antigravity_paints_the_letters() {
        let screen = screen(60, 12, 100);
        screen.feed(agy(&["Count the orders", "> of deniz"]).as_bytes());
        screen.feed(lines(20).as_bytes());
        screen.feed("    > npm test\r\n> quoted\r\n\x1b[1;34m> bold without a line above\x1b[m\r\n".as_bytes());
        screen.feed("────\r\n\x1b[94m>\x1b[m typed and not sent\r\n────".as_bytes());
        let found_here = found(&screen, AGY, 5);
        assert_eq!((texts(&found_here), found_here[0].row), (vec!["Count the orders > of deniz"], 1));
        assert_eq!(found(&screen, CLAUDE, 5), [], "each agent has its own way");
    }

    /// `session-15` AC-4, in a wide and in a narrow pane.
    #[test]
    fn ac_4_codex_paints_a_block_around_what_was_sent() {
        let line = "─".repeat(30);
        for (cols, first) in [(60, &["Count the orders by month"][..]), (24, &["Count the orders", "by month"][..])] {
            let screen = screen(cols, 12, 100);
            screen.feed(codex(cols.into(), first).as_bytes());
            screen.feed("\x1b[2m• \x1b[m1\r\n".as_bytes());
            screen.feed(lines(20).as_bytes());
            // Quoted by the agent, at the edge too; a row of a menu; one painted without the block.
            screen.feed("  › a quoted message\r\n› another\r\n\x1b[36;1m› 1. Yes\x1b[m\r\n".as_bytes());
            screen.feed("\x1b[48;5;238m› chosen\x1b[m\r\n\r\n".as_bytes());
            screen.feed(codex(cols.into(), &["Say only OK."]).as_bytes());
            screen.feed(format!("• OK\r\n{line}\r\n\x1b[1m›\x1b[m not sent yet\r\n{line}").as_bytes());
            let found_here = found(&screen, CODEX, 5);
            assert_eq!(texts(&found_here), ["Count the orders by month", "Say only OK."], "{cols}");
            assert_eq!(found_here[0].row, 1);
            assert_eq!(text_at(&screen, found_here[1].row), "› Say only OK.");
            assert_eq!(found(&screen, CLAUDE, 5), [], "each agent has its own way");
        }
    }

    /// `session-15` AC-4: so it draws where it does not know how many colours there are, as on Windows.
    #[test]
    fn ac_4_codex_without_colours_is_told_by_its_pale_sign() {
        let screen = screen(24, 12, 100);
        screen.feed("› not from it\r\n\r\n\x1b[2m› \x1b[mCount the orders\r\n  by month\r\n\r\n\r\n".as_bytes());
        screen.feed("\x1b[2m• \x1b[m1\r\n".as_bytes());
        screen.feed(lines(20).as_bytes());
        // Below its own words, in its answer, and in a menu there is no such sign after an empty row.
        screen.feed("\r\n  \x1b[2m› \x1b[mquoted\r\n• words\r\n\x1b[2m› \x1b[mno row between\r\n\r\n› 1. Yes\r\n".as_bytes());
        screen.feed(
            "\r\n\x1b[2m› \x1b[mSay only OK.\r\n\r\n\r\n\x1b[2m• \x1b[mOK\r\n\r\n\x1b[1m›\x1b[m not sent yet\r\n".as_bytes(),
        );
        let found_here = found(&screen, CODEX, 5);
        assert_eq!(texts(&found_here), ["Count the orders by month", "Say only OK."]);
        assert_eq!(found_here[0].row, 2);
    }

    #[test]
    fn a_long_prompt_is_one_line_of_its_beginning() {
        let screen = screen(60, 12, 100);
        screen.feed(claude(60, &["First", "", "  ❯ in the middle  ", "ışık 👍🏽"]).as_bytes());
        screen.feed(claude(60, &["word word word word word word word word word word"; 9]).as_bytes());
        let found = found(&screen, CLAUDE, 5);
        assert_eq!(found[0].text, "First ❯ in the middle ışık 👍🏽");
        assert_eq!(found[1].text.chars().count(), LENGTH);
        assert!(found[1].text.starts_with("word word "));
    }

    /// One that the terminal broke, not the agent, goes on at the left edge.
    #[test]
    fn no_letter_is_lost_where_the_terminal_breaks_a_row() {
        let screen = screen(20, 12, 100);
        screen.feed(b"\x1b[48;5;237m\xe2\x9d\xaf look at the table of refunds\x1b[K\x1b[m\r\n");
        assert_eq!(texts(&found(&screen, CLAUDE, 5)), ["look at the table of refunds"]);
    }

    #[test]
    fn the_newest_are_kept_and_the_view_stays() {
        let screen = screen(60, 12, 1000);
        for n in 1..=30 {
            screen.feed(claude(60, &[format!("Task {n}").as_str()]).as_bytes());
            screen.feed(lines(15).as_bytes());
        }
        screen.parser().screen_mut().set_scrollback(77);
        assert_eq!(texts(&found(&screen, CLAUDE, 3)), ["Task 28", "Task 29", "Task 30"]);
        assert_eq!(found(&screen, CLAUDE, 100).len(), 30);
        assert_eq!(found(&screen, CLAUDE, 0), []);
        assert_eq!(screen.parser().screen().scrollback(), 77);
    }

    /// Recorded: made narrower, the terminal has the first row of the prompt at the edge twice.
    #[test]
    fn a_first_row_that_a_resize_doubled_is_one_prompt() {
        let screen = screen(60, 12, 100);
        screen.feed("\x1b[48;2;50;50;50m❯ Add a cart to the shop\x1b[m\r\n".as_bytes());
        screen.feed(claude(40, &["Add a cart to the", "shop"]).as_bytes());
        let once = found(&screen, CLAUDE, 5);
        assert_eq!((texts(&once), once[0].row), (vec!["Add a cart to the shop"], 1));
        // Two that only follow each other stay two.
        screen.feed(claude(60, &["yes"]).as_bytes());
        screen.feed(claude(60, &["yes"]).as_bytes());
        assert_eq!(texts(&found(&screen, CLAUDE, 5)), ["Add a cart to the shop", "yes", "yes"]);
    }

    /// A narrower terminal cuts its history off at the right; the text is still there.
    #[test]
    fn a_narrower_terminal_still_knows_the_whole_prompt() {
        let screen = screen(60, 6, 100);
        screen.feed(claude(60, &["Add a cart to the shop of deniz and elif"]).as_bytes());
        screen.feed(lines(20).as_bytes());
        screen.parser().screen_mut().set_size(cells(6), cells(20));
        assert_eq!(texts(&found(&screen, CLAUDE, 5)), ["Add a cart to the shop of deniz and elif"]);
    }

    /// The input box of an agent. Its next output begins with [`AWAY`], which takes it away.
    const BOX: &str = "────\r\n❯ \r\n────";
    const AWAY: &str = "\x1b[2A\r\x1b[J";

    thread_local! {
        /// The rows of the history that were in sight of a reading, and so are wide now.
        pub(super) static READ: std::cell::RefCell<std::collections::BTreeSet<usize>> = std::cell::RefCell::default();
    }

    fn read_rows() -> usize {
        READ.with_borrow(std::collections::BTreeSet::len)
    }

    #[test]
    fn a_first_reading_goes_back_a_thousand_rows() {
        let screen = screen(60, 12, 10_000);
        screen.feed(claude(60, &["Long ago"]).as_bytes());
        screen.feed(lines(1_200).as_bytes());
        screen.feed(claude(60, &["Lately"]).as_bytes());
        screen.feed((lines(900) + BOX).as_bytes());
        screen.parser().screen_mut().set_scrollback(77);
        assert_eq!(texts(&found(&screen, CLAUDE, 5)), ["Lately"]);
        assert!(read_rows() <= REACH, "{} rows", read_rows());
        assert_eq!(screen.parser().screen().scrollback(), 77);
    }

    /// Rows that were on the screen at a reading are not read again in the history.
    #[test]
    fn an_agent_at_work_costs_no_history() {
        let screen = screen(60, 40, 2_000);
        screen.feed((claude(60, &["Add a cart"]) + BOX).as_bytes());
        let (mut earlier, now) = (Earlier::default(), Instant::now());
        for _ in 0..500 {
            earlier.read(&screen, CLAUDE, 5, now);
            screen.feed((AWAY.to_owned() + &lines(10) + BOX).as_bytes());
        }
        assert!(read_rows() <= 40, "{} rows of 5000", read_rows());
    }

    #[test]
    fn prompts_stay_known_beyond_the_reach_until_they_fall_off() {
        let screen = screen(60, 12, 3_000);
        let (mut earlier, now) = (Earlier::default(), Instant::now());
        screen.feed((claude(60, &["First", "of deniz"]) + BOX).as_bytes());
        earlier.read(&screen, CLAUDE, 5, now);
        let first = earlier.prompts()[0].clone();
        for round in 0..400 {
            let sent = if round == 200 { claude(60, &["Second"]) } else { lines(10) };
            screen.feed((AWAY.to_owned() + &sent + BOX).as_bytes());
            earlier.read(&screen, CLAUDE, 5, now);
            assert_eq!(earlier.prompts().contains(&first), screen.gone() <= first.row, "round {round}");
            for prompt in earlier.prompts() {
                assert_eq!(
                    text_at(&screen, prompt.row),
                    format!("❯ {}", &prompt.text[..5 + usize::from(prompt.text.len() == 6)])
                );
            }
        }
        assert!(screen.gone() > 900, "the history is full");
        assert_eq!(texts(earlier.prompts()), ["Second"]);
        let second = earlier.prompts()[0].clone();
        assert!(earlier.show(&screen, &second));
        assert_eq!(screen.parser().screen().rows(0, 60).next().unwrap().trim_end(), "❯ Second");
    }

    /// Much output at once, as after a while in which nobody saw the terminal.
    #[test]
    fn rows_that_were_never_on_a_read_screen_are_read() {
        let screen = screen(60, 12, 10_000);
        let (mut earlier, now) = (Earlier::default(), Instant::now());
        screen.feed((claude(60, &["First"]) + BOX).as_bytes());
        earlier.read(&screen, CLAUDE, 5, now);
        screen.feed((AWAY.to_owned() + &lines(300) + &claude(60, &["Second"]) + &lines(300) + BOX).as_bytes());
        earlier.read(&screen, CLAUDE, 5, now);
        assert_eq!(texts(earlier.prompts()), ["First", "Second"]);
        // Beyond the reach it is not seen, and those that are known stand where they stood.
        let sent = AWAY.to_owned() + &claude(60, &["Third"]) + &lines(1_200) + &claude(60, &["Fourth"]) + BOX;
        screen.feed(sent.as_bytes());
        earlier.read(&screen, CLAUDE, 5, now);
        assert_eq!(texts(earlier.prompts()), ["First", "Second", "Fourth"]);
        assert_eq!(text_at(&screen, earlier.prompts()[1].row), "❯ Second");
    }

    #[test]
    fn another_history_is_read_anew() {
        type Change = fn(&Screen);
        let changes: [(&str, Change); 6] = [
            ("cleared", |screen| screen.feed(b"\x1b[2J\x1b[3J\x1b[H")),
            ("reset", |screen| screen.feed(b"\x1bc")),
            ("reset, and longer than before", |screen| {
                screen.feed(b"\x1bc");
                screen.feed(lines(1_200).as_bytes());
            }),
            ("narrower", |screen| screen.parser().set_size(cells(30), cells(40))),
            ("higher", |screen| screen.parser().set_size(cells(40), cells(60))),
            ("ended", |screen| crate::last_screen::lay_out(&mut screen.parser(), cells(8), 3_000)),
        ];
        for (what, change) in changes {
            let screen = screen(60, 30, 3_000);
            let (mut earlier, now) = (Earlier::default(), Instant::now());
            // Farther back than a reading that begins anew goes.
            screen.feed((claude(60, &["First"]) + &lines(20) + BOX).as_bytes());
            earlier.read(&screen, CLAUDE, 5, now);
            screen.feed((AWAY.to_owned() + &lines(REACH) + BOX).as_bytes());
            earlier.read(&screen, CLAUDE, 5, now);
            let first = earlier.prompts()[0].clone();
            change(&screen);
            screen.feed(("\r\n".to_owned() + &lines(7) + &claude(60, &["Again"]) + &lines(40) + BOX).as_bytes());
            if what == "cleared" || what.starts_with("reset") {
                assert!(!earlier.clone().show(&screen, &first), "{what}: it is gone");
            }
            earlier.read(&screen, CLAUDE, 5, now);
            assert_eq!(texts(earlier.prompts()), texts(&found(&screen, CLAUDE, 5)), "{what}");
            assert_eq!(earlier.prompts().last().unwrap().text, "Again", "{what}");
            for prompt in earlier.prompts() {
                assert_eq!(text_at(&screen, prompt.row), format!("❯ {}", prompt.text), "{what}");
            }
        }
    }

    /// The agent draws its screen anew and what is on it moves. Then all of it leaves the screen.
    #[test]
    fn a_prompt_that_moved_on_the_screen_is_at_its_new_row_or_nowhere() {
        let screen = screen(60, 30, 1_000);
        let (mut earlier, now) = (Earlier::default(), Instant::now());
        screen.feed((lines(40) + &claude(60, &["First"]) + &lines(15) + BOX).as_bytes());
        earlier.read(&screen, CLAUDE, 5, now);
        let was = earlier.prompts()[0].clone();
        screen.feed(("\x1b[H\x1b[J".to_owned() + &lines(6) + &claude(60, &["First"]) + &lines(40) + BOX).as_bytes());
        assert!(!earlier.clone().show(&screen, &was), "another text is there now");
        earlier.read(&screen, CLAUDE, 5, now);
        for prompt in earlier.prompts() {
            assert_eq!(text_at(&screen, prompt.row), "❯ First");
        }
    }

    /// Whatever comes between two readings: a mark stands at its prompt, and all prompts have one.
    #[test]
    fn marks_and_prompts_agree_through_a_long_day() {
        let screen = screen(60, 24, 1_500);
        let (mut earlier, now) = (Earlier::default(), Instant::now());
        let mut dice = 7_u32;
        let mut roll = |sides: u32| {
            dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (dice >> 16) % sides
        };
        screen.feed(BOX.as_bytes());
        let mut sent = Vec::new();
        for round in 0..3_000 {
            let mut out = AWAY.to_owned();
            if roll(8) == 0 {
                // Now and then the same words again.
                sent.push(if roll(3) == 0 { "go on".to_owned() } else { format!("Task {round}") });
                out += &claude(60, &[sent[sent.len() - 1].as_str()]);
            } else {
                let most = if roll(20) == 0 { 90 } else { 9 };
                out += &lines(roll(most) as usize);
            }
            screen.feed((out + BOX).as_bytes());
            if roll(3) == 0 {
                continue;
            }
            earlier.read(&screen, CLAUDE, 20, now);
            for prompt in earlier.prompts() {
                assert_eq!(text_at(&screen, prompt.row), format!("❯ {}", prompt.text), "round {round}");
            }
            let last = &sent[sent.len() - earlier.prompts().len()..];
            assert_eq!(texts(earlier.prompts()), last, "round {round}");
            assert!(earlier.prompts().len() == 20 || screen.gone() > 0 || earlier.prompts().len() == sent.len());
        }
        assert!(screen.gone() > 5_000);
    }

    /// Antigravity clears everything after a resize and prints its conversation again.
    #[test]
    fn a_conversation_that_is_printed_again_is_there_once() {
        let screen = screen(60, 12, 100);
        let talk = agy(&["Count the orders"]) + &lines(20) + &agy(&["Now by month"]) + &lines(20);
        screen.feed(talk.as_bytes());
        screen.feed(b"\x1b[2J\x1b[3J\x1b[H");
        screen.feed(("wider\r\n".to_owned() + &talk).as_bytes());
        let now = found(&screen, AGY, 5);
        assert_eq!(texts(&now), ["Count the orders", "Now by month"]);
        assert_eq!(text_at(&screen, now[1].row), "> Now by month");
    }

    /// So comes the history when a terminal is opened again, and so stays that of an ended agent.
    #[test]
    fn a_history_that_was_laid_out_again_has_the_same_prompts() {
        for (agent, sent) in [(CLAUDE, claude(60, &["Add a cart", "for deniz"])), (AGY, agy(&["Add a cart", "for deniz"]))] {
            let screen = screen(60, 12, 100);
            screen.feed((lines(3) + &sent + &lines(30)).as_bytes());
            let before = found(&screen, agent, 5);
            assert_eq!(texts(&before), ["Add a cart for deniz"]);
            crate::last_screen::lay_out(&mut screen.parser(), cells(8), 100);
            assert_eq!(found(&screen, agent, 5), before, "{agent}");
        }
    }

    #[test]
    fn a_program_that_fills_the_screen_and_an_unknown_agent_have_none() {
        let screen = screen(60, 12, 100);
        screen.feed(claude(60, &["Add a cart"]).as_bytes());
        for agent in ["OpenCode", "", "cmd"] {
            assert_eq!(found(&screen, agent, 5), [], "{agent}");
        }
        screen.feed(b"\x1b[?1049h");
        screen.feed(claude(60, &["Add a cart"]).as_bytes());
        assert_eq!(found(&screen, CLAUDE, 5), []);
        screen.feed(b"\x1b[?1049l");
        assert_eq!(found(&screen, CLAUDE, 5).len(), 1);
    }

    #[test]
    fn a_prompt_is_brought_to_the_top() {
        let screen = screen(60, 12, 100);
        screen.feed(claude(60, &["First"]).as_bytes());
        screen.feed(lines(30).as_bytes());
        screen.feed(claude(60, &["Last"]).as_bytes());
        let mut earlier = Earlier::default();
        earlier.read(&screen, CLAUDE, 5, Instant::now());
        let found = earlier.prompts().to_vec();
        let first_row = || screen.parser().screen().rows(0, 60).next().unwrap().trim_end().to_owned();
        assert!(earlier.show(&screen, &found[0]));
        assert_eq!(first_row(), "❯ First");
        assert!(earlier.show(&screen, &found[1]));
        assert_eq!(screen.parser().screen().scrollback(), 0, "it stands on the last page");
    }

    #[test]
    fn the_terminal_is_read_only_after_output_and_not_too_often() {
        let screen = screen(60, 12, 100);
        let start = Instant::now();
        let mut earlier = Earlier::default();
        assert_eq!(earlier.due(screen.version(), start), Some(start), "never read");
        earlier.read(&screen, CLAUDE, 5, start);
        assert_eq!(earlier.due(screen.version(), start), None);
        screen.feed(claude(60, &["Add a cart"]).as_bytes());
        assert_eq!(earlier.due(screen.version(), start), Some(start + AGAIN_AFTER));
        let later = start + 3 * AGAIN_AFTER;
        assert_eq!(earlier.due(screen.version(), later), Some(later));
        earlier.read(&screen, CLAUDE, 5, later);
        assert_eq!(texts(earlier.prompts()), ["Add a cart"]);
    }
}
