//! A paste that an agent shows as it was written, not as one folded line (`session-12`).
#![allow(clippy::unwrap_used)]
use weavr_app_model::open_paste::{LINES, MOST, SIGNS, pieces};

fn lines(count: usize) -> String {
    (1..=count).map(|n| format!("order {n} was sent")).collect::<Vec<_>>().join("\r")
}

/// Every piece is one the agent does not fold.
fn small(pieces: &[&str]) {
    for piece in pieces {
        assert!(!piece.is_empty() && piece.matches('\r').count() <= 2, "{piece:?}");
        assert!(piece.encode_utf16().count() <= SIGNS, "{piece:?}");
    }
}

/// AC-1: nothing is added, left out or changed.
#[test]
fn ac_1_the_pieces_are_the_text() {
    let hard = "npm run a \\\r  --two \\\r\r\r\tb\r    c  \r\u{15f}\u{131}k\r\r# d\r/e\r@f\r!g";
    let wide = "\u{1f468}\u{200d}\u{1f469}".repeat(400);
    for text in [lines(4), lines(18), lines(LINES), lines(LINES) + "\r", hard.into(), "a".repeat(2_000), wide, "\r".repeat(9)] {
        let all = pieces(&text).unwrap();
        assert_eq!(all.concat(), text);
        small(&all);
    }
}

/// AC-2: what the agent would not fold goes as it always did.
#[test]
fn ac_2_a_short_paste_is_one_piece() {
    for text in ["", "a", "a\rb\rc", "a\rb\r"] {
        assert_eq!(pieces(text), None, "{text:?}");
    }
}

/// AC-2: a long one would fill the screen.
#[test]
fn ac_2_a_long_paste_is_one_piece() {
    assert_eq!(pieces(&lines(LINES + 1)), None);
    assert!(pieces(&"a".repeat(MOST)).is_some());
    assert_eq!(pieces(&"a".repeat(MOST + 1)), None);
}
