//! The last prompts a person sent to the agent in a terminal, found in what the app keeps of that
//! terminal, so that somebody can go back to one. They are only read: nothing is written anywhere.
//!
//! An agent draws a sent prompt behind the sign of its input row but paints it, and paints neither
//! the input row, nor what is typed there and not sent, nor what the agent quotes. An agent that
//! uses the screen of full-screen programs leaves no history, so there is nothing to find.

use std::time::{Duration, Instant};

use weavr_types::Provider;

/// So much of a prompt is shown.
pub const LENGTH: usize = 200;
/// New output is looked through at most this often.
pub const AGAIN_AFTER: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    /// Its first row, counted from the oldest one the terminal has now.
    pub row: usize,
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
}

impl Look {
    /// `None` for an agent that leaves no history or whose prompts nobody has looked at.
    fn of(agent: &str) -> Option<Look> {
        match Provider::ALL.into_iter().find(|tool| tool.name() == agent)? {
            Provider::ClaudeCode => Some(Look::Filled),
            Provider::Antigravity => Some(Look::Coloured),
            Provider::OpenCode | Provider::Codex => None,
        }
    }

    /// The paint of a sent prompt, which all its rows have at the left edge. Which colour it is
    /// depends on the agent's theme.
    fn paint(self, cell: &vt100::Cell) -> Option<vt100::Color> {
        let colour = match self {
            Look::Filled => cell.bgcolor(),
            Look::Coloured if cell.bold() => cell.fgcolor(),
            Look::Coloured => return None,
        };
        (colour != vt100::Color::Default).then_some(colour)
    }

    fn is_sign(self, cell: &vt100::Cell) -> bool {
        match self {
            Look::Filled => matches!(cell.contents(), "❯" | ">"),
            Look::Coloured => cell.contents() == ">",
        }
    }
}

/// The history and the screen as one list of rows, the oldest first.
struct Rows<'a> {
    screen: &'a mut vt100::Screen,
    look: Look,
    above: usize,
    page: usize,
}

impl Rows<'_> {
    fn len(&self) -> usize {
        self.above + self.page
    }

    /// Scrolls `row` in sight unless it is there; its place on the page.
    fn bring(&mut self, row: usize) -> u16 {
        let top = self.above - self.screen.scrollback();
        let top = if row < top {
            // The way goes up: the whole page above is wanted next.
            row.saturating_sub(self.page - 1)
        } else if row >= top + self.page {
            row.min(self.above)
        } else {
            top
        };
        self.screen.set_scrollback(self.above - top);
        u16::try_from(row - top).unwrap_or_default()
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
        self.has_sign(row) && self.paint(row).is_some() && (matches!(self.look, Look::Filled) || row == 0 || below_a_line(self))
    }

    /// The words of `row` behind the sign, also those that a narrower window cuts off.
    fn words(&mut self, row: usize) -> String {
        let at = self.bring(row);
        let mut text = String::new();
        for cell in (1..).map_while(|col| self.screen.cell(at, col)) {
            match cell.contents() {
                "" if cell.is_wide_continuation() => {}
                "" => text.push(' '),
                contents => text.push_str(contents),
            }
        }
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The prompt whose first row is `first`; `None` for one that stands there twice.
    fn prompt(&mut self, first: usize) -> Option<Prompt> {
        let paint = self.paint(first);
        let mut text = self.words(first);
        for row in first + 1..self.len() {
            if text.chars().count() >= LENGTH || self.paint(row) != paint {
                break;
            }
            let more = self.words(row);
            if self.has_sign(row) {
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
        }
        Some(Prompt { row: first, text: text.chars().take(LENGTH).collect() })
    }
}

/// The last `count` prompts to `agent` (the name people read), the oldest first. The view stays
/// where it is.
///
/// It reads from the newest row on and stops at the last one it needs. A row of the history that is
/// read, as one that is scrolled to, takes the memory of the whole width from then on: call it only
/// for a terminal in sight.
pub fn prompts(screen: &mut vt100::Screen, agent: &str, count: usize) -> Vec<Prompt> {
    let Some(look) = Look::of(agent).filter(|_| !screen.alternate_screen()) else {
        return Vec::new();
    };
    let was = screen.scrollback();
    let (above, page) = (screen.scrollback_len(), usize::from(screen.size().0.get()));
    let mut rows = Rows { screen, look, above, page };
    let mut found = Vec::new();
    for row in (0..rows.len()).rev() {
        if found.len() >= count {
            break;
        }
        if rows.begins(row) {
            found.extend(rows.prompt(row));
        }
    }
    found.reverse();
    screen.set_scrollback(was);
    found
}

/// Where `was` stands in the list of the next reading. Output only moves rows up, when the oldest
/// ones fall off. `None` for one that fell off itself, and mostly after a resize, which can move
/// rows down: then the newer list is the one to show.
pub fn again<'a>(now: &'a [Prompt], was: &Prompt) -> Option<&'a Prompt> {
    now.iter().rfind(|prompt| prompt.row <= was.row && prompt.text == was.text)
}

/// Scrolls so that `prompt` is the first row in sight, or as near to it as the terminal goes.
pub fn show(screen: &mut vt100::Screen, prompt: &Prompt) {
    screen.set_scrollback(screen.scrollback_len().saturating_sub(prompt.row));
}

/// The prompts as they were last read.
#[derive(Default)]
pub struct Earlier {
    pub prompts: Vec<Prompt>,
    /// Which text of the terminal was read ([`crate::link::Screen::version`]), and when.
    read: Option<(usize, Instant)>,
}

impl Earlier {
    /// When the terminal is to be read again, `None` while its text is the one that was read.
    pub fn due(&self, version: usize, now: Instant) -> Option<Instant> {
        match self.read {
            None => Some(now),
            Some((read, _)) if read == version => None,
            Some((_, at)) => Some(now.max(at + AGAIN_AFTER)),
        }
    }

    pub fn read(&mut self, screen: &crate::link::Screen, agent: &str, count: usize, now: Instant) {
        let mut parser = screen.parser();
        self.read = Some((screen.version(), now));
        self.prompts = prompts(parser.screen_mut(), agent, count);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::link::{Screen, cells};

    const CLAUDE: &str = "Claude Code";
    const AGY: &str = "Antigravity";

    fn screen(cols: u16, rows: u16, history: usize) -> std::sync::Arc<Screen> {
        let screen = Screen::new();
        *screen.parser() = vt100::Parser::new(cells(rows), cells(cols), history);
        screen
    }

    fn found(screen: &Screen, agent: &str, count: usize) -> Vec<Prompt> {
        prompts(screen.parser().screen_mut(), agent, count)
    }

    fn texts(prompts: &[Prompt]) -> Vec<&str> {
        prompts.iter().map(|prompt| prompt.text.as_str()).collect()
    }

    /// What stands at `row`, also when it is not in sight.
    fn text_at(screen: &Screen, row: usize) -> String {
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
        assert_eq!(found(&screen, AGY, 5), [Prompt { row: 1, text: "Count the orders > of deniz".into() }]);
        assert_eq!(found(&screen, CLAUDE, 5), [], "each agent has its own way");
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
        assert_eq!(found(&screen, CLAUDE, 5), [Prompt { row: 1, text: "Add a cart to the shop".into() }]);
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

    #[test]
    fn a_prompt_is_found_again_after_output_and_after_old_lines_went() {
        let screen = screen(60, 12, 100);
        for n in 1..=3 {
            screen.feed(claude(60, &[format!("Task {n}").as_str(), "go on"]).as_bytes());
            screen.feed(claude(60, &["continue"]).as_bytes());
            screen.feed(lines(20).as_bytes());
        }
        let mut was = found(&screen, CLAUDE, 5);
        assert_eq!(was.len(), 5);
        let (third, last) = (was[3].clone(), was[4].clone());
        assert_eq!((third.text.as_str(), last.text.as_str()), ("Task 3 go on", "continue"));
        for round in 0..90 {
            screen.feed(format!("  more {round}\r\n").as_bytes());
            let now = found(&screen, CLAUDE, 5);
            for prompt in &was {
                let Some(same) = again(&now, prompt) else { continue };
                assert!(same.row <= prompt.row, "rows only go up");
                assert!(text_at(&screen, same.row).starts_with(&format!("❯ {}", &prompt.text[..6])));
            }
            was = now;
        }
        assert_eq!(again(&was, &third), None, "it fell off");
        assert_eq!(again(&was, &last), was.last(), "one row a line");
        screen.feed(lines(200).as_bytes());
        assert_eq!(found(&screen, CLAUDE, 5), [], "all of them did");
    }

    /// Of two with the same words the one that was meant is found.
    #[test]
    fn equal_prompts_are_told_apart_by_their_place() {
        let at = |row| Prompt { row, text: "continue".into() };
        let now = [at(10), at(40), at(90)];
        assert_eq!(again(&now, &at(12)), Some(&now[0]));
        assert_eq!(again(&now, &at(89)), Some(&now[1]));
        assert_eq!(again(&now, &at(4)), None, "it fell off, and the next one is another");
        assert_eq!(again(&now, &Prompt { row: 90, text: "stop".into() }), None);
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
        for agent in ["OpenCode", "Codex", "", "cmd"] {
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
        let found = found(&screen, CLAUDE, 5);
        let first_row = || screen.parser().screen().rows(0, 60).next().unwrap().trim_end().to_owned();
        show(screen.parser().screen_mut(), &found[0]);
        assert_eq!(first_row(), "❯ First");
        show(screen.parser().screen_mut(), &found[1]);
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
        assert_eq!(texts(&earlier.prompts), ["Add a cart"]);
    }
}
