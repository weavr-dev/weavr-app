//! The emojis that are offered while somebody writes (`conversation-5`, W-3). They are characters
//! of the text. None is joined out of several with a joining sign, and none is the flag of a
//! country: the first fall apart when a text is cleaned (D-5), of the second Windows draws letters.
use std::sync::LazyLock;

use crate::search;
use crate::text::Lang;

/// In the order in which they are shown; each is a text of the catalog.
pub const KINDS: [&str; 8] =
    ["emoji.faces", "emoji.people", "emoji.hearts", "emoji.nature", "emoji.food", "emoji.doing", "emoji.things", "emoji.signs"];

/// So many are kept as those used last.
const LAST: usize = 18;

#[derive(Debug, PartialEq, Eq)]
pub struct Emoji {
    pub sign: &'static str,
    pub kind: &'static str,
    /// Its name and other words for it.
    en: (&'static str, &'static str),
    tr: &'static str,
    /// The other words that find it in Turkish: the English ones do too.
    words: String,
}

impl Emoji {
    pub fn name(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => self.en.0,
            Lang::Tr => self.tr,
        }
    }
}

static ALL: LazyLock<Vec<Emoji>> = LazyLock::new(|| {
    let mut kind = KINDS[0];
    let mut all = Vec::new();
    for line in include_str!("../../../locales/emojis.txt").lines() {
        if let Some(name) = line.strip_prefix("# ") {
            kind = KINDS.into_iter().find(|kind| kind.strip_prefix("emoji.") == Some(name)).unwrap_or(kind);
        } else if let [sign, en, more_en, tr, more_tr] = line.split(" | ").collect::<Vec<_>>()[..] {
            let words = format!("{more_tr} {en} {more_en}");
            all.push(Emoji { sign, kind, en: (en, more_en), tr, words });
        }
    }
    all
});

pub fn all() -> &'static [Emoji] {
    &ALL
}

pub fn known(sign: &str) -> Option<&'static Emoji> {
    ALL.iter().find(|e| e.sign == sign)
}

/// Those that fit what was typed, the best first; all of them for nothing.
pub fn find(typed: &str, lang: Lang) -> Vec<&'static Emoji> {
    search::rank(typed, ALL.iter(), |e| match lang {
        Lang::En => e.en,
        Lang::Tr => (e.tr, &e.words),
    })
    .collect()
}

/// Puts one that was picked in front of those used last.
pub fn used(last: &mut Vec<String>, sign: &str) {
    last.retain(|s| s != sign);
    last.insert(0, sign.to_owned());
    last.truncate(LAST);
}

/// The heading of those used last; a text of the catalog like each of `KINDS`.
pub const LAST_USED: &str = "emoji.last";

/// A part of the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shelf {
    pub heading: Option<&'static str>,
    pub emojis: Vec<&'static Emoji>,
}

/// What the picker shows: for a search what fits, else those used last and then all by kind.
pub fn shelves(typed: &str, last: &[String], lang: Lang) -> Vec<Shelf> {
    let all = if typed.trim().is_empty() {
        let last = Shelf { heading: Some(LAST_USED), emojis: last.iter().filter_map(|sign| known(sign)).collect() };
        let of = |kind| Shelf { heading: Some(kind), emojis: ALL.iter().filter(|e| e.kind == kind).collect() };
        std::iter::once(last).chain(KINDS.map(of)).collect()
    } else {
        vec![Shelf { heading: None, emojis: find(typed, lang) }]
    };
    all.into_iter().filter(|shelf| !shelf.emojis.is_empty()).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
}

/// Where an arrow leads from the emoji `at`, counted over all shelves, with `columns` in a row.
pub fn step(shelves: &[Shelf], columns: usize, at: usize, how: Step) -> usize {
    let mut rows = Vec::new();
    let mut end = 0;
    for shelf in shelves {
        for row in shelf.emojis.chunks(columns.max(1)) {
            rows.push(end..end + row.len());
            end += row.len();
        }
    }
    let at = at.min(end.saturating_sub(1));
    let Some(row) = rows.iter().position(|row| row.contains(&at)) else { return 0 };
    let in_row = |n: usize| rows.get(n).map(|to| (to.start + at - rows[row].start).min(to.end - 1));
    match how {
        Step::Left => at.saturating_sub(1),
        Step::Right => (at + 1).min(end - 1),
        Step::Up => row.checked_sub(1).and_then(in_row).unwrap_or(at),
        Step::Down => in_row(row + 1).unwrap_or(at),
    }
}
