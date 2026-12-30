//! How a conversation is read at a glance (`conversation-5`, L-1 to L-3): which message has a head,
//! where a day begins, and what is set off in a text. None of it changes what a message is.
use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use crate::emojis;
use crate::sealed;
use crate::talk::{ALL, Message, command_word, named_at};
use crate::time::{DAY, date};

/// What one person writes for so long stands below one head.
const TOGETHER: i64 = 5 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line<'a> {
    /// A day begins, counted from 1970-01-01.
    Day(i64),
    Message {
        of: &'a Message,
        /// Whether it says who wrote it, and when.
        head: bool,
    },
    /// Something about a computer or a person, at its time.
    News(&'a sealed::Line),
}

/// `local` gives a time as the clock on the wall shows it, for each time by itself: an hour is
/// added or taken away twice a year. `news`: the oldest first.
pub fn lines<'a>(messages: &[&'a Message], news: &[&'a sealed::Line], local: impl Fn(i64) -> i64) -> Vec<Line<'a>> {
    let mut out = Vec::with_capacity(messages.len() + 1);
    let mut last_day = None;
    let mut above: Option<&Message> = None;
    let mut news = news.iter().peekable();
    let mut begins = |at_ms: i64, out: &mut Vec<Line<'a>>| {
        let day = local(at_ms).div_euclid(DAY);
        let is_new = last_day.replace(day) != Some(day);
        out.extend(is_new.then_some(Line::Day(day)));
        is_new
    };
    for m in messages {
        while let Some(line) = news.next_if(|line| line.at_ms <= m.at_ms) {
            begins(line.at_ms, &mut out);
            out.push(Line::News(line));
            above = None;
        }
        if begins(m.at_ms, &mut out) {
            above = None;
        }
        let same = |h: &Message| {
            (h.mine, &h.login, &h.account) == (m.mine, &m.login, &m.account) && (m.at_ms - h.at_ms).abs() < TOGETHER
        };
        let head = !above.is_some_and(same);
        if head {
            above = Some(m);
        }
        out.push(Line::Message { of: m, head });
    }
    for line in news {
        begins(line.at_ms, &mut out);
        out.push(Line::News(line));
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    Today,
    Yesterday,
    /// With its year if that is not this one.
    On {
        day: u32,
        month: u32,
        year: Option<i32>,
    },
}

pub fn day(which: i64, today: i64) -> Day {
    match today - which {
        0 => Day::Today,
        1 => Day::Yesterday,
        _ => {
            let (year, month, day) = date(which);
            Day::On { day, month, year: (year != date(today).0).then_some(year) }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Me,
    Person,
    Command,
}

/// The names that are addressed and the commands that somebody shows, in the order of the text.
/// `me`: each login of this person.
/// `everyone`: what `@all` is here, if it is a name at all.
pub fn marks(
    text: &str,
    me: &[impl AsRef<str>],
    everyone: Option<Mark>,
    known: &[impl AsRef<str>],
    commands: &[impl AsRef<str>],
) -> Vec<(Range<usize>, Mark)> {
    let mut out = Vec::new();
    let mut before = None;
    for (at, sign) in text.char_indices() {
        let previous = before.replace(sign);
        if sign == '@' {
            let is = |login: &str| named_at(text, at, login);
            let person = || known.iter().map(AsRef::as_ref).find(|login| is(login)).map(|login| (login.len(), Mark::Person));
            let all = || everyone.filter(|_| is(ALL)).map(|mark| (ALL.len(), mark));
            let own = || me.iter().map(AsRef::as_ref).find(|login| is(login)).map(|login| (login.len(), Mark::Me));
            let found = own().or_else(all).or_else(person);
            out.extend(found.map(|(len, mark)| (at..at + 1 + len, mark)));
        } else if sign == '/' && previous.is_none_or(char::is_whitespace) {
            let word = text[at..].split_whitespace().next().and_then(command_word).unwrap_or_default();
            if commands.iter().any(|c| c.as_ref().eq_ignore_ascii_case(word)) {
                out.push((at..at + 1 + word.len(), Mark::Command));
            }
        }
    }
    out
}

/// Up to three emojis and nothing else.
pub fn is_large(text: &str) -> bool {
    let signs: Vec<&str> = text.graphemes(true).filter(|s| !s.trim().is_empty()).take(4).collect();
    (1..=3).contains(&signs.len()) && signs.iter().all(|sign| is_emoji(sign))
}

/// Also those that are not offered here: somebody else may write with another program.
fn is_emoji(sign: &str) -> bool {
    let bare = |s: &str| s.trim_end_matches('\u{fe0f}').to_owned();
    let picture = |c: char| matches!(c, '\u{1f300}'..='\u{1f64f}' | '\u{1f680}'..='\u{1f6ff}' | '\u{1f7e0}'..='\u{1f7eb}' | '\u{1f900}'..='\u{1faff}');
    let letter_of_flag = |c: char| matches!(c, '\u{1f1e6}'..='\u{1f1ff}');
    let flag = sign.chars().count() == 2 && sign.chars().all(letter_of_flag);
    flag || sign.chars().next().is_some_and(picture) || emojis::all().iter().any(|e| bare(e.sign) == bare(sign))
}

/// The letter in somebody's circle.
pub fn letter(name: &str) -> String {
    name.graphemes(true).next().map_or("?".to_owned(), str::to_uppercase)
}
