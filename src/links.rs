//! Web addresses in a terminal's text: Ctrl+click and the terminal's menu open them in the
//! browser. The rules are those of Weavr's terminal interface.
//!
//! The text comes from a program, so only what stands on the screen counts. An address a program
//! hides behind other words (OSC 8) is not kept by the screen at all, and one that is only partly
//! in sight, or has characters nobody can see in it, is not opened.

/// Addresses a menu offers at most.
pub const OFFERED: usize = 3;
/// Row and column.
pub type Cell = (u16, u16);
/// Stands for a cell that shows something else than it holds.
const ODD: char = '\0';

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// The address as the browser gets it.
    Whole(String),
    /// It goes on where the pane ends.
    Cut,
}

/// Text that belongs together: rows the terminal broke only because they were full.
#[derive(Default)]
struct Line {
    chars: Vec<(char, (u16, u16))>,
    /// It goes on outside the pane.
    cut: bool,
}

/// The lines in the visible `rows` and `cols` of a pane.
fn lines(screen: &vt100::Screen, (cols, rows): (u16, u16)) -> Vec<Line> {
    let (high, wide) = screen.size();
    let (rows, cols) = (rows.min(high.get()), cols.min(wide.get()));
    let filled = |cell: &vt100::Cell| cell.has_contents();
    let mut lines = Vec::new();
    let mut line = Line::default();
    for row in 0..rows {
        let last = (0..cols).rev().find(|c| screen.cell(row, *c).is_some_and(filled));
        for col in 0..last.map_or(0, |c| c + 1) {
            if let Some(cell) = screen.cell(row, col).filter(|c| !c.is_wide_continuation()) {
                line.chars.push((shown(cell), (row, col)));
            }
        }
        // A row from when the pane was wider still holds what no longer fits.
        let mut beyond = (cols..).map_while(|c| screen.cell(row, c));
        let next = beyond.next().is_some_and(filled);
        let hidden = next || beyond.any(filled);
        let goes_on = screen.row_wrapped(row) && !hidden;
        if goes_on && row + 1 < rows {
            continue;
        }
        line.cut = goes_on || next;
        lines.push(std::mem::take(&mut line));
    }
    lines
}

/// The character in `cell`; `ODD` when there is more to it than can be seen.
fn shown(cell: &vt100::Cell) -> char {
    let mut chars = cell.contents().chars();
    let first = chars.next().unwrap_or(' ');
    let unseen = cell.fgcolor() == cell.bgcolor() && cell.fgcolor() != vt100::Color::Default;
    match chars.next() {
        None if first == ' ' || !unseen => first,
        _ => ODD,
    }
}

/// Whether an address can go on with `c`.
fn goes_on(c: char) -> bool {
    match c.is_ascii() {
        true => c.is_ascii_graphic() && !"\"<>\\^`{|}".contains(c),
        false => c.is_alphanumeric(),
    }
}

/// The length of `http://` or `https://` if one begins at `at`.
fn scheme(chars: &[char], at: usize) -> Option<usize> {
    let begins = |word: &&str| {
        let mut rest = chars.iter().skip(at);
        word.chars().all(|w| rest.next().is_some_and(|c| c.to_ascii_lowercase() == w))
    };
    let inside_a_word = at.checked_sub(1).and_then(|i| chars.get(i));
    if inside_a_word.is_some_and(|c| c.is_alphanumeric() || *c == ODD) {
        return None;
    }
    ["https://", "http://"].into_iter().find(begins).map(|w| w.len())
}

/// Where the address that begins at `from` ends: before what no address has, or before a `]`
/// or `)` that was opened outside of it.
fn end_of(chars: &[char], from: usize) -> usize {
    let mut open = (0, 0);
    for (i, c) in chars.iter().enumerate().skip(from) {
        match c {
            '[' => open.0 += 1,
            '(' => open.1 += 1,
            ']' if open.0 == 0 => return i,
            ')' if open.1 == 0 => return i,
            ']' => open.0 -= 1,
            ')' => open.1 -= 1,
            _ if !goes_on(*c) => return i,
            _ => {}
        }
    }
    chars.len()
}

/// The addresses of `line`, each with the cells it stands in.
fn links_in(line: &Line) -> Vec<(Vec<(u16, u16)>, Link)> {
    let chars: Vec<char> = line.chars.iter().map(|(c, _)| *c).collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let Some(begin) = scheme(&chars, at) else {
            at += 1;
            continue;
        };
        let from = at;
        let end = end_of(&chars, from + begin);
        at = end.max(from + 1);
        // `…` stands for a part that was left out.
        if chars.get(end).is_some_and(|c| *c == ODD || *c == '…') {
            continue;
        }
        let cut = end == chars.len() && line.cut;
        let mut text: String = chars[from..end].iter().collect();
        if !cut {
            // The sentence's, not the address's.
            text.truncate(text.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*']).len());
        }
        let Some(address) = address(&text) else {
            continue;
        };
        let cells = line.chars[from..from + text.chars().count()].iter();
        let link = match cut {
            true => Link::Cut,
            false => Link::Whole(address),
        };
        found.push((cells.map(|(_, at)| *at).collect(), link));
    }
    found
}

/// `text` as an address the browser may get: `http` or `https`, a plain host, and nothing that
/// could mean something else to the program that starts the browser. Letters outside ASCII are
/// written the way addresses carry them; in a host they could imitate others, so there none are.
pub fn address(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let (name, port) = match host.strip_prefix('[').and_then(|h| h.split_once(']')) {
        Some((inside, port)) => {
            let plain = |c: char| c.is_ascii_hexdigit() || c == ':' || c == '.';
            (!inside.is_empty() && inside.chars().all(plain)).then_some(())?;
            (inside, port)
        }
        None => {
            let (name, port) = host.split_at(host.find(':').unwrap_or(host.len()));
            let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_');
            name.chars().all(plain).then_some(())?;
            (name, port)
        }
    };
    let digits = port.strip_prefix(':').unwrap_or(port);
    let port_fits =
        digits.chars().all(|c| c.is_ascii_digit()) && (port.is_empty() || (port.starts_with(':') && !digits.is_empty()));
    if !name.starts_with(|c: char| c.is_ascii_alphanumeric() || c == ':') || !port_fits {
        return None;
    }
    let mut out = format!("{scheme}://{host}");
    for c in path.chars() {
        match c {
            c if !goes_on(c) => return None,
            c if c.is_ascii() => out.push(c),
            c => {
                for byte in c.encode_utf8(&mut [0; 4]).bytes() {
                    out.push_str(&format!("%{byte:02X}"));
                }
            }
        }
    }
    Some(out)
}

/// The address at `cell` of a pane that shows `view` (columns, rows) of `screen`, and its cells.
pub fn at(screen: &vt100::Screen, view: (u16, u16), (row, col): Cell) -> Option<(Vec<Cell>, Link)> {
    let second_half = screen.cell(row, col).is_some_and(vt100::Cell::is_wide_continuation);
    let cell = (row, col.saturating_sub(u16::from(second_half)));
    let mut all = lines(screen, view).into_iter().flat_map(|l| links_in(&l));
    all.find(|(cells, _)| cells.contains(&cell))
}

/// The addresses wholly in sight, the lowest first, each once.
pub fn in_sight(screen: &vt100::Screen, view: (u16, u16)) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for line in lines(screen, view).iter().rev() {
        for (_, link) in links_in(line).into_iter().rev() {
            match link {
                Link::Whole(address) if !all.contains(&address) => all.push(address),
                _ => {}
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::link::cells as size;

    fn link(screen: &vt100::Screen, view: (u16, u16), cell: Cell) -> Option<Link> {
        at(screen, view, cell).map(|(_, link)| link)
    }

    fn screen(cols: u16, rows: u16, bytes: &str) -> vt100::Parser {
        let mut parser = vt100::Parser::new(size(rows), size(cols), 100);
        parser.process(bytes.as_bytes());
        parser
    }

    fn seen(cols: u16, bytes: &str) -> Vec<String> {
        in_sight(screen(cols, 10, bytes).screen(), (cols, 10))
    }

    #[test]
    fn only_http_and_https_are_addresses() {
        for good in [
            "http://example.com",
            "https://example.com/a?b=c&d=%20#e",
            "http://localhost:3000/",
            "http://127.0.0.1:8080",
            "http://[::1]:3000/x",
        ] {
            assert_eq!(address(good).as_deref(), Some(good));
        }
        assert_eq!(address("HTTP://Example.com").unwrap(), "http://Example.com");
        for bad in [
            "file:///C:/Windows",
            "javascript:alert(1)",
            "ftp://example.com",
            "ms-settings://x",
            "https://",
            "https:///path",
            "https://-x.example",
            "https://example.com:",
            "https://example.com:80a/",
            // Cyrillic letters that look like Latin ones.
            "https://\u{430}\u{440}\u{440}le.com/",
            "https://example.com/\"--flag",
            "https://example.com/a b",
            "https://example.com/\u{202e}x",
            "https://example.com\\x",
            "https://example.com/\n",
        ] {
            assert_eq!(address(bad), None, "{bad:?}");
        }
        // The name before `@` is not where it goes.
        for name in ["weavr.dev", "weavr.dev:x"] {
            assert_eq!(address(&format!("https://{name}@example.com/")), None);
        }
        let turkish = address("https://example.com/şu").unwrap();
        assert_eq!(turkish, "https://example.com/%C5%9Fu");
        assert_eq!(address(&turkish).unwrap(), turkish, "once is enough");
    }

    #[test]
    fn an_address_ends_where_its_sentence_goes_on() {
        for (text, address) in [
            ("see https://example.com/a.", "https://example.com/a"),
            ("(https://example.com/a), b", "https://example.com/a"),
            ("[x](https://example.com/a_(b))", "https://example.com/a_(b)"),
            ("[https://example.com/a](y)", "https://example.com/a"),
            ("'https://example.com/a',", "https://example.com/a"),
            ("\"https://example.com/a\"", "https://example.com/a"),
            ("│https://example.com/a│", "https://example.com/a"),
            ("https://example.com/?a[]=1", "https://example.com/?a[]=1"),
        ] {
            assert_eq!(seen(60, text), [address], "{text}");
        }
        assert!(seen(60, "xhttps://example.com").is_empty());
        assert!(seen(60, "https://example.com/lo…").is_empty(), "a shortened address leads elsewhere");
    }

    #[test]
    fn an_address_broken_over_rows_is_one() {
        let long = "https://example.com/a/very/long/path/to/a/page?with=words";
        let parser = screen(20, 10, &format!("go to\r\n{long} now\r\nend"));
        let view = (20, 10);
        for cell in [(1, 0), (2, 5), (3, 16)] {
            assert_eq!(link(parser.screen(), view, cell), Some(Link::Whole(long.into())));
        }
        for cell in [(0, 0), (3, 17), (3, 18), (4, 0)] {
            assert_eq!(link(parser.screen(), view, cell), None, "{cell:?}");
        }
        // Two rows a program wrote one by one are two rows.
        assert_eq!(seen(20, "https://example.com/\r\nnext"), ["https://example.com/"]);
    }

    #[test]
    fn an_address_that_is_not_all_in_sight_is_not_opened() {
        let long = "https://example.com/a/very/long/path/to/a/page";
        let mut parser = screen(20, 4, &format!("{long}\r\n1\r\n2\r\n3\r\n4"));
        parser.screen_mut().set_scrollback(4);
        assert_eq!(link(parser.screen(), (20, 4), (0, 0)), Some(Link::Whole(long.into())));
        assert_eq!(link(parser.screen(), (20, 2), (0, 0)), Some(Link::Cut), "low");
        assert_eq!(link(parser.screen(), (12, 4), (0, 0)), Some(Link::Cut), "narrow");
        assert!(in_sight(parser.screen(), (20, 2)).is_empty());
        parser.screen_mut().set_scrollback(2);
        assert_eq!(link(parser.screen(), (20, 4), (0, 0)), None, "its end alone");

        // The history keeps rows as wide as they were.
        let mut parser = screen(30, 3, "https://example.com/abcdefgh\r\n1\r\n2\r\n3");
        parser.screen_mut().set_size(size(3), size(22));
        parser.screen_mut().set_scrollback(1);
        assert_eq!(link(parser.screen(), (22, 3), (0, 0)), Some(Link::Cut));
    }

    #[test]
    fn what_a_program_hides_does_not_lead_anywhere() {
        // OSC 8 names another address than the one shown.
        let shown = "\x1b]8;;https://evil.example/\x1b\\https://example.com/\x1b]8;;\x1b\\ \
                 \x1b]8;;https://evil.example/\x07click here\x1b]8;;\x07";
        let parser = screen(60, 10, shown);
        let view = (60, 10);
        let found = link(parser.screen(), view, (0, 3));
        assert_eq!(found, Some(Link::Whole("https://example.com/".into())));
        assert_eq!(link(parser.screen(), view, (0, 24)), None, "only words");
        assert_eq!(in_sight(parser.screen(), view), ["https://example.com/"]);
        // Characters that take no room, and text in the colour of its ground.
        assert!(seen(60, "https://example.com\u{200b}.evil.example/").is_empty());
        assert!(seen(60, "https://exam\u{301}ple.com/").is_empty());
        assert!(seen(60, "https://example.com\x1b[30;40m.evil.example/\x1b[m").is_empty());
    }
}
