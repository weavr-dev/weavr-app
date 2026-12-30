//! What is offered while somebody writes to the team (`conversation-5`, W-1 to W-5): which list
//! belongs to the word before the cursor, what is in it, and what a pick writes. And where the
//! cursor may stand: never inside a sign.
use std::ops::Range;

use unicode_segmentation::GraphemeCursor;
use weavr_client::ShownCommands;

use crate::numbers::Number;
use crate::search;
use crate::talk::{ALL, Person, Room, TeamCommand, names, part_of_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    People,
    Commands,
    /// Pull requests and issues (`conversation-7`).
    Numbers,
    Emojis,
}

impl List {
    pub fn sign(self) -> char {
        match self {
            List::People => '@',
            List::Commands => '/',
            List::Numbers => '#',
            List::Emojis => ':',
        }
    }

    /// Whether its sign opens it after this character: only at the beginning of a word, so not in
    /// an address, a path or a time.
    pub(crate) fn opens_after(self, before: Option<char>) -> bool {
        match before {
            None => true,
            Some(c) if c.is_whitespace() => true,
            // A command counts only as a word of its own.
            Some(_) if self == List::Commands => false,
            // A bracket, a quotation mark, an emoji.
            Some(c) => matches!(c, '(' | '[' | '{' | '"' | '\'') || !c.is_ascii() && !c.is_alphanumeric(),
        }
    }
}

/// A word that opens a list, up to the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Begun<'a> {
    pub list: List,
    /// Where its sign stands.
    pub at: usize,
    cursor: usize,
    text: &'a str,
}

/// A text, and where the cursor stands in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub text: String,
    pub cursor: usize,
}

/// A command that a teammate shows, or one's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub owner: Person,
    /// Without the slash.
    pub name: String,
    pub mine: bool,
}

pub fn begun(text: &str, cursor: usize) -> Option<Begun<'_>> {
    let before = text.get(..cursor)?;
    let after_sign = before.trim_end_matches(part_of_name).len();
    let typed = &before[after_sign..];
    let mut signs = before[..after_sign].char_indices().rev();
    let (at, sign) = signs.next()?;
    let list = [List::People, List::Commands, List::Numbers, List::Emojis].into_iter().find(|list| list.sign() == sign)?;
    let fits = match list {
        List::People | List::Numbers => true,
        List::Commands => typed.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
        // A smiley and a time are none.
        List::Emojis => typed.chars().take(2).filter(|c| c.is_alphabetic()).count() == 2,
    };
    (fits && list.opens_after(signs.next().map(|(_, c)| c))).then_some(Begun { list, at, cursor, text })
}

impl Begun<'_> {
    /// Without the sign.
    pub fn typed(&self) -> &str {
        &self.text[self.at + self.list.sign().len_utf8()..self.cursor]
    }

    pub fn person(&self, login: &str) -> Written {
        self.word(login, &format!("@{login}"))
    }

    /// In the room of a team a command calls something only at whom the message names. One's own
    /// always names its owner: whoever reads it may have one of the same name.
    pub fn command(&self, command: &Shown, to_all: bool) -> Written {
        let Shown { owner, name, mine } = command;
        let among_all = !to_all || names(self.text, ALL);
        let named = !mine && among_all || names(self.text, &owner.login);
        self.word(name, &if named { format!("/{name}") } else { format!("@{} /{name}", owner.login) })
    }

    pub fn everyone(&self) -> Written {
        self.person(ALL)
    }

    pub fn number(&self, number: &Number) -> Written {
        self.word(&number.number.to_string(), &number.written())
    }

    pub fn emoji(&self, sign: &str) -> Written {
        self.put(sign, self.cursor)
    }

    /// With a space after it. The cursor may stand inside the name that is picked: the rest of it
    /// goes too, but no other word.
    fn word(&self, name: &str, with: &str) -> Written {
        let typed = self.typed();
        let rest = &self.text[self.cursor..];
        let rest = &rest[..rest.find(|c| !part_of_name(c)).unwrap_or(rest.len())];
        let whole = format!("{typed}{rest}");
        let same = !typed.is_empty() && name.get(..whole.len()).is_some_and(|n| n.eq_ignore_ascii_case(&whole));
        let end = self.cursor + if same { rest.len() } else { 0 };
        let mut written = self.put(with, end);
        if !written.text[written.cursor..].starts_with(' ') {
            written.text.insert(written.cursor, ' ');
        }
        written.cursor += 1;
        written
    }

    fn put(&self, with: &str, end: usize) -> Written {
        let mut text = self.text.to_owned();
        text.replace_range(self.at..end, with);
        Written { text, cursor: self.at + with.len() }
    }
}

/// Those whose name begins with it first; oneself is not among them.
pub fn people<'a>(typed: &str, all: &'a [Person], me: &str) -> Vec<&'a Person> {
    let mut others: Vec<&Person> = all.iter().filter(|p| p.account != me).collect();
    others.sort_by_key(|p| p.login.to_lowercase());
    search::rank(typed, others.into_iter(), |p| (p.login.as_str(), "")).collect()
}

/// Where everyone stands among `found`, those who were found for what was typed: first, but after
/// whoever is called like that, so that nobody who begins a name writes to everyone. `words` say it in the
/// language of the app. `None`: it is not meant.
pub fn place_of_everyone(typed: &str, found: &[&Person], words: &str) -> Option<usize> {
    let typed = typed.to_lowercase();
    let begins = |name: &str| name.to_lowercase().starts_with(&typed);
    let is_meant = [ALL, "everyone", words].into_iter().any(begins);
    let before = if typed.is_empty() { 0 } else { found.iter().take_while(|p| begins(&p.login)).count() };
    is_meant.then_some(before)
}

/// What the readers of this room show, and one's `own` whether shown or not: `people` are those of
/// its team now. The names of somebody who left stay known for a while and are not for it.
pub fn shown_in(room: &Room, people: &[Person], me: &Person, all: &[ShownCommands], own: &[TeamCommand]) -> Vec<Shown> {
    let reads = |p: &&Person| p.account != me.account && (room.to_all || p.account == room.id);
    let of = |p: &Person| all.iter().filter(|c| c.account == p.account).flat_map(|c| &c.names).cloned().collect::<Vec<_>>();
    let theirs = |p: &Person| of(p).into_iter().map(|name| Shown { owner: p.clone(), name, mine: false }).collect::<Vec<_>>();
    let mut shown: Vec<Shown> = people.iter().filter(reads).flat_map(theirs).collect();
    shown.extend(own.iter().filter(|c| c.is_of(&room.team)).map(|c| Shown {
        owner: me.clone(),
        name: c.name.clone(),
        mine: true,
    }));
    // One writes to them: theirs come first, also with the same name.
    shown.sort_by_key(|c| (c.mine, c.name.to_lowercase(), c.owner.login.to_lowercase()));
    shown
}

/// Those that begin like what was typed first.
pub fn commands<'a>(typed: &str, shown: &'a [Shown]) -> Vec<&'a Shown> {
    search::rank(typed, shown.iter(), |c| (c.name.as_str(), "")).collect()
}

/// The sign of a list written over `at`, as a word of its own so that the list opens.
pub fn with_sign(text: &str, at: Range<usize>, list: List) -> Written {
    let apart = if list.opens_after(text[..at.start].chars().next_back()) { "" } else { " " };
    let sign = format!("{apart}{}", list.sign());
    let mut whole = text.to_owned();
    whole.replace_range(at.clone(), &sign);
    Written { text: whole, cursor: at.start + sign.len() }
}

/// Where the sign before `at` begins. A sign as people see it: a letter with its accent, an emoji
/// with its skin tone.
pub fn before(text: &str, at: usize) -> usize {
    let at = whole(text, at);
    GraphemeCursor::new(at, text.len(), true).prev_boundary(text, 0).ok().flatten().unwrap_or(0)
}

/// Where the sign at `at` ends.
pub fn after(text: &str, at: usize) -> usize {
    let at = whole(text, at);
    GraphemeCursor::new(at, text.len(), true).next_boundary(text, 0).ok().flatten().unwrap_or(text.len())
}

/// The nearest place at `at` or before it where the cursor may stand.
pub fn whole(text: &str, at: usize) -> usize {
    let at = (0..=at.min(text.len())).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    if cursor.is_boundary(text, 0).unwrap_or(true) {
        return at;
    }
    cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0)
}
