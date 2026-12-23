//! What a screen reader gets of a terminal: its rows as text, and which of them are news.

/// So many new rows are told; whoever wants more reads the terminal.
const MOST_ROWS: usize = 12;
const MOST_LETTERS: usize = 1000;

/// A row as text, with what a reader needs to go through it by letter and by word.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    /// Ends with a line break.
    pub text: String,
    /// How many bytes each letter has; the line break is one.
    pub lengths: Vec<u8>,
    /// The letters with which words begin. A reader knows only the first 256.
    pub words: Vec<u8>,
}

impl Line {
    /// From the letters in its cells, an empty one for a blank. Blanks at the end are left out,
    /// but not before the letter `keep`, where the cursor is.
    pub fn of<'a>(cells: impl Iterator<Item = &'a str>, keep: usize) -> Line {
        let mut cells: Vec<&str> = cells.map(|cell| if cell.is_empty() { " " } else { cell }).collect();
        let used = cells.iter().rposition(|cell| *cell != " ").map_or(0, |last| last + 1);
        cells.truncate(used.max(keep));
        cells.push("\n");
        let blank = |at: usize| at == 0 || cells.get(at - 1) == Some(&" ");
        let starts = (0..cells.len() - 1).filter(|at| cells.get(*at) != Some(&" ") && blank(*at));
        Line {
            words: starts.filter_map(|at| u8::try_from(at).ok()).collect(),
            lengths: cells.iter().map(|cell| u8::try_from(cell.len()).unwrap_or(u8::MAX)).collect(),
            text: cells.concat(),
        }
    }
}

/// A screen that stood still: its rows, and the one with the cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Still {
    pub rows: Vec<String>,
    pub cursor: usize,
}

/// The rows that are new since `before`, and whether there are more than are told. Not among
/// them: what only moved, and the row in which somebody types.
pub fn news(before: &Still, now: &Still) -> (Vec<String>, bool) {
    let mut old: Vec<&str> = before.rows.iter().map(|row| row.trim_end()).collect();
    let typed = old.get(before.cursor).copied().unwrap_or_default();
    let mut echo = !typed.is_empty();
    let mut out = Vec::new();
    for (at, row) in now.rows.iter().enumerate() {
        let row = row.trim_end();
        if let Some(same) = old.iter().position(|o| *o == row) {
            old.swap_remove(same);
            continue;
        }
        if echo && (row.starts_with(typed) || at == now.cursor && typed.starts_with(row)) {
            echo = false;
            continue;
        }
        let words = without_frame(row);
        if words.chars().any(char::is_alphanumeric) {
            out.push(words.to_owned());
        }
    }
    let mut letters = 0;
    let fit = out.iter().rev().take(MOST_ROWS).take_while(|row| {
        letters += row.chars().count();
        letters <= MOST_LETTERS
    });
    let skipped = out.len() - fit.count();
    (out.split_off(skipped), skipped > 0)
}

/// Lines and corners that programs draw around their text.
fn without_frame(row: &str) -> &str {
    row.trim_matches(|c: char| c.is_whitespace() || ('\u{2500}'..='\u{259f}').contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn still(rows: &[&str], cursor: usize) -> Still {
        Still { rows: rows.iter().map(|row| (*row).to_owned()).collect(), cursor }
    }

    fn told(before: (&[&str], usize), now: (&[&str], usize)) -> Vec<String> {
        news(&still(before.0, before.1), &still(now.0, now.1)).0
    }

    #[test]
    fn a_row_is_text_by_letters_and_words() {
        let cells = ["❯", "", "g", "o", "", "ş", "", ""];
        let line = Line::of(cells.into_iter(), 0);
        assert_eq!(line, Line { text: "❯ go ş\n".into(), lengths: vec![3, 1, 1, 1, 1, 2, 1], words: vec![0, 2, 5] });
        // The cursor behind the last letter has a place, too.
        assert_eq!(Line::of(cells.into_iter(), 7).text, "❯ go ş \n");
        assert_eq!(Line::of([""; 4].into_iter(), 0).text, "\n");
        assert!(Line::of(["a", ""].into_iter().cycle().take(600), 0).words.len() <= 256);
    }

    #[test]
    fn what_a_command_printed_is_told_and_the_command_is_not() {
        let before = ["C:\\code>"];
        let now = ["C:\\code>dir", "orders.rs", "refunds.rs", "", "C:\\code>"];
        assert_eq!(told((&before, 0), (&now, 4)), ["orders.rs", "refunds.rs"]);
        assert_eq!(told((&["C:\\code>di"], 0), (&["C:\\code>dir"], 0)), [""; 0], "typing");
        assert_eq!(told((&["C:\\code>dir"], 0), (&["C:\\code>di"], 0)), [""; 0], "and taking back");
        assert_eq!(told((&["$ run"], 0), (&["$ run", "Proceed? [y/N]"], 1)), ["Proceed? [y/N]"]);
    }

    #[test]
    fn rows_that_moved_are_no_news_and_the_same_words_once_more_are() {
        assert_eq!(told((&["one", "two", "$"], 2), (&["two", "$ x", "ok", "$"], 3)), ["ok"]);
        assert_eq!(told((&["ok", "$"], 1), (&["ok", "$ x", "ok", "$"], 3)), ["ok"]);
    }

    #[test]
    fn frames_are_not_read_out() {
        let now = ["╭──────╮", "│ Tests passed. │", "╰──────╯", "❯"];
        assert_eq!(told((&["❯"], 0), (&now, 3)), ["Tests passed."]);
    }

    #[test]
    fn the_last_rows_of_many() {
        let many: Vec<String> = (1..=40).map(|n| format!("line {n}")).collect();
        let (rows, more) = news(&Still::default(), &Still { rows: many, cursor: 0 });
        assert_eq!((rows.len(), rows[0].as_str(), more), (12, "line 29", true));
        let (rows, more) = news(&Still::default(), &still(&["a".repeat(900).as_str(), "b".repeat(900).as_str()], 0));
        assert_eq!((rows.len(), more), (1, true));
        assert!(!news(&Still::default(), &still(&["one"], 0)).1);
    }
}
