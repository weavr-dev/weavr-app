//! What a program that has ended left on its screen. Nobody draws it anew when the pane changes,
//! so it is laid out again here: its lowest lines stay in sight and the others can be scrolled to.
use std::num::NonZeroU16;

/// Gives the screen `rows` rows and keeps every line. Its width stays: lines are not broken anew.
pub fn lay_out<C: vt100::Callbacks + Default>(parser: &mut vt100::Parser<C>, rows: NonZeroU16, history: usize) {
    let (_, cols) = parser.screen().size();
    let lines = lines(parser);
    let callbacks = std::mem::take(parser.callbacks_mut());
    *parser = vt100::Parser::new_with_callbacks(rows, cols, history, callbacks);
    parser.process(b"\x1b[?25l");
    for (i, line) in lines.iter().enumerate() {
        parser.process(if i == 0 { b"".as_slice() } else { b"\r\n" });
        // Each line stands for itself: no colour of the one before.
        parser.process(b"\x1b[m");
        parser.process(line.as_bytes());
    }
}

/// All lines, the history first, without the empty ones at the end.
fn lines<C: vt100::Callbacks>(parser: &mut vt100::Parser<C>) -> Vec<String> {
    let screen = parser.screen_mut();
    let (_, cols) = screen.size();
    let cols = cols.get();
    let above = screen.scrollback_len();
    let mut out = Vec::new();
    for up in (1..=above).rev() {
        screen.set_scrollback(up);
        out.extend(screen.rows_formatted(0, cols).next());
    }
    screen.set_scrollback(0);
    out.extend(screen.rows_formatted(0, cols));
    let used = screen.rows(0, cols).collect::<Vec<_>>().iter().rposition(|row| !row.trim().is_empty());
    out.truncate(above + used.map_or(0, |last| last + 1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::cells;

    fn screen(rows: u16, cols: u16, lines: usize) -> vt100::Parser {
        let mut parser = vt100::Parser::new(cells(rows), cells(cols), 100);
        for n in 1..=lines {
            parser.process(format!("{}\x1b[31mline {n}\x1b[m", if n == 1 { "" } else { "\r\n" }).as_bytes());
        }
        parser
    }

    fn seen(parser: &vt100::Parser) -> Vec<String> {
        parser.screen().contents().lines().map(str::to_owned).collect()
    }

    #[test]
    fn in_a_lower_pane_the_last_lines_stay_and_the_others_are_above() {
        let mut parser = screen(6, 20, 9);
        lay_out(&mut parser, cells(3), 100);
        assert_eq!(seen(&parser), ["line 7", "line 8", "line 9"]);
        assert_eq!(parser.screen().cell(0, 0).map(|c| c.fgcolor()), Some(vt100::Color::Idx(1)));
        parser.screen_mut().set_scrollback(6);
        assert_eq!(seen(&parser), ["line 1", "line 2", "line 3"]);
    }

    #[test]
    fn it_can_grow_again_and_loses_nothing() {
        let mut parser = screen(6, 20, 4);
        for rows in [2, 9, 6] {
            lay_out(&mut parser, cells(rows), 100);
        }
        assert_eq!(seen(&parser), ["line 1", "line 2", "line 3", "line 4"]);
    }

    /// A program that filled the screen and left it filled, as an agent does that crashed.
    #[test]
    fn a_line_as_wide_as_the_screen_is_not_broken() {
        let mut parser = vt100::Parser::new(cells(4), cells(6), 100);
        parser.process(b"\x1b[?1049habcdef\x1b[2;1Hghijkl\x1b[3;1Hend");
        lay_out(&mut parser, cells(2), 100);
        assert_eq!(seen(&parser), ["ghijkl", "end"]);
        parser.screen_mut().set_scrollback(1);
        assert_eq!(seen(&parser), ["abcdef", "ghijkl"]);
    }
}
