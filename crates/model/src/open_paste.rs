//! Pastes that an agent shows as they were written (`session-12`). Claude Code folds a paste of four
//! lines or of some hundred signs to one line that only counts them. It folds each paste by itself,
//! so the text comes as several small ones, one behind the other. No key is pressed in between: what
//! does not take a paste, as a question on the screen, does not take these either.

/// Lines of a paste that is shown open; a longer one would fill the screen.
pub const LINES: usize = 50;
/// UTF-16 units of such a paste.
pub const MOST: usize = 5_000;
/// Line breaks in one piece; three are folded.
const BREAKS: usize = 2;
/// UTF-16 units of one piece; 900 are folded.
pub const SIGNS: usize = 700;

/// The pieces of a text whose line breaks are `\r`. `None` when it goes as one: it is not folded
/// anyway, or is too long to be open.
pub fn pieces(text: &str) -> Option<Vec<&str>> {
    let units = text.encode_utf16().count();
    let breaks = text.matches('\r').count();
    if breaks <= BREAKS && units <= SIGNS || units > MOST || text.trim_end_matches('\r').split('\r').count() > LINES {
        return None;
    }
    let (mut all, mut from, mut signs, mut breaks) = (Vec::new(), 0, 0, 0);
    for (at, ch) in text.char_indices() {
        if breaks == BREAKS || signs + ch.len_utf16() > SIGNS {
            all.push(&text[from..at]);
            (from, signs, breaks) = (at, 0, 0);
        }
        signs += ch.len_utf16();
        breaks += usize::from(ch == '\r');
    }
    all.push(&text[from..]);
    Some(all)
}
