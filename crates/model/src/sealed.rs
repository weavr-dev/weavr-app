//! What a room says about computers and about messages that are encrypted between them
//! (`conversation-10`, section 5): where each of it stands, and what comes first. Whether a case holds
//! is the service's word alone; here nothing is concluded that it did not send.
use weavr_client::{KnownBy, KnownComputer, KnownPerson, LineCase, TalkLine};

use crate::text::printable;

/// A name in a sentence has at most so many signs: logins have 39.
const LONGEST_NAME: usize = 40;
/// So many people are named in the line at the field; all of them stand in the settings.
pub const NAMED: usize = 3;

/// Where a line stands. It is never shut by hand: it goes when it does not hold any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    /// Above the room, one at a time: it needs something from the person.
    Above,
    /// At the field: what becomes of that which is written there now.
    AtField,
    /// Among the messages, at its time. It needs nothing.
    Among,
    /// In the window with the code that it is about, and nowhere else.
    AtItsCode,
}

/// What needs something from the person, the gravest first.
const ABOVE: &[LineCase] = &[
    LineCase::OtherKey,
    LineCase::NotOpened,
    LineCase::OwnNewComputer,
    LineCase::OtherAccount,
    LineCase::KeyLost,
    LineCase::KeyUnreadable,
    LineCase::ListUnreadable,
    LineCase::OwnNotJoined,
    LineCase::NewComputerAlone,
    LineCase::FirstKeyLate,
    LineCase::RefusedNotLocked,
    LineCase::ClocksDiffer,
];

/// The same for what is said at the field.
const AT_FIELD: &[LineCase] = &[
    LineCase::NoKeyHere,
    LineCase::NotSentHere,
    LineCase::ServerTooOld,
    LineCase::NoKey,
    LineCase::NotLockedYet,
    LineCase::NotLockedHere,
    LineCase::NotLocked,
];

/// A line as it is shown. Its names were chosen by somebody else; one that is missing is empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub case: LineCase,
    pub at_ms: i64,
    /// `None`: it is about this person or this computer.
    pub room: Option<String>,
    pub account: Option<String>,
    pub who: String,
    pub device: Option<String>,
    pub computer: String,
    pub other: String,
}

/// A name that somebody else chose, as it can stand in a sentence that asks for a press: on one line,
/// short, and unable to end its quotation marks.
pub fn name(text: &str) -> String {
    short(&on_one_line(text))
}

fn on_one_line(text: &str) -> String {
    let text = printable(text).replace(['"', '\u{201c}', '\u{201d}'], "");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn short(words: &str) -> String {
    match words.char_indices().nth(LONGEST_NAME) {
        Some((end, _)) => format!("{}…", words[..end].trim_end()),
        None => words.to_owned(),
    }
}

/// The name of a computer in a line: the first one and, in brackets, that of now if it is another. Each
/// is cut by itself, so that a long one does not hide the other.
fn computer_name(text: &str) -> String {
    let words = on_one_line(text);
    match words.strip_suffix(')').and_then(|both| both.rsplit_once(" (")) {
        Some((first, now)) => format!("{} ({})", short(first), short(now)),
        None => short(&words),
    }
}

/// The lines that this app has words for.
pub fn lines(list: &[TalkLine]) -> Vec<Line> {
    let called = |text: &Option<String>| text.as_deref().map(computer_name).unwrap_or_default();
    let one = |line: &TalkLine| Line {
        case: line.case,
        at_ms: line.at_ms,
        room: line.room.clone(),
        account: line.account.clone(),
        who: line.login.as_deref().map(name).unwrap_or_default(),
        device: line.device.clone(),
        computer: called(&line.computer),
        other: called(&line.other),
    };
    list.iter().filter(|line| line.case != LineCase::Unknown).map(one).collect()
}

impl Line {
    pub fn stands(&self) -> Stands {
        match self.case {
            case if ABOVE.contains(&case) => Stands::Above,
            case if AT_FIELD.contains(&case) => Stands::AtField,
            LineCase::CodeUsedUp => Stands::AtItsCode,
            _ => Stands::Among,
        }
    }

    /// Its text in the catalog.
    pub fn words(&self) -> &'static str {
        match self.case {
            LineCase::NotLocked => "sealed.not_locked",
            LineCase::NotLockedYet => "sealed.not_locked_yet",
            LineCase::NotLockedHere => "sealed.not_locked_here",
            LineCase::NoKey => "sealed.no_key",
            LineCase::RefusedNotLocked => "sealed.refused_not_locked",
            LineCase::NewPerson => "sealed.new_person",
            LineCase::NewComputer => "sealed.new_computer",
            LineCase::NewComputerAlone => "sealed.new_computer_alone",
            LineCase::FirstKeyLate => "sealed.first_key_late",
            LineCase::OtherAccount => "sealed.other_account",
            LineCase::OtherLogin => "sealed.other_login",
            LineCase::ComputerRemoved => "sealed.computer_removed",
            LineCase::ComputerNotNamed => "sealed.computer_not_named",
            LineCase::OwnNewComputer => "sealed.own_new_computer",
            LineCase::OwnNotJoined => "sealed.own_not_joined",
            LineCase::Compared => "sealed.compared",
            LineCase::OtherKey => "sealed.other_key",
            LineCase::NotOpened => "sealed.not_opened",
            LineCase::ClocksDiffer => "sealed.clocks_differ",
            LineCase::KeyUnreadable => "sealed.key_unreadable",
            LineCase::KeyLost => "sealed.key_lost",
            LineCase::NotSentHere => "sealed.not_sent_here",
            LineCase::NoKeyHere => "sealed.no_key_here",
            LineCase::ListUnreadable => "sealed.list_unreadable",
            LineCase::WentOn => "sealed.went_on",
            LineCase::OwnFirstSeen => "sealed.own_first_seen",
            LineCase::FirstDayAgain => "sealed.first_day_again",
            LineCase::CodeUsedUp => "sealed.code_over",
            // Those without words never become a line.
            LineCase::ServerTooOld | LineCase::Unknown => "sealed.server_too_old",
        }
    }

    /// Whether "It is elif" goes with it (N-4).
    pub fn is_theirs(&self) -> bool {
        matches!(self.case, LineCase::NewComputerAlone | LineCase::FirstKeyLate | LineCase::OtherAccount)
    }
}

/// What stands above a room, or above the list while none is open: the gravest first, and of two
/// alike the newer one.
pub fn above<'a>(lines: &'a [Line], room: Option<&str>) -> Vec<&'a Line> {
    let here = |line: &&Line| line.room.is_none() || line.room.as_deref() == room;
    let grave = |line: &Line| ABOVE.iter().position(|case| *case == line.case);
    let mut all: Vec<_> = lines.iter().filter(here).filter(|line| grave(line).is_some()).collect();
    all.sort_by_key(|line| (grave(line), -line.at_ms));
    all
}

/// Whether something needs its person anywhere: in a room, or about them or this computer.
pub fn asks(lines: &[Line]) -> bool {
    lines.iter().any(|line| line.stands() == Stands::Above)
}

/// Whether a room of the list has something above it that is its own.
pub fn asks_in(lines: &[Line], room: &str) -> bool {
    lines.iter().any(|line| line.room.as_deref() == Some(room) && line.stands() == Stands::Above)
}

/// What stands at the field of a room, each case once and with everybody it is about.
pub fn at_field<'a>(lines: &'a [Line], room: &str) -> Vec<(&'a Line, Vec<&'a str>)> {
    let here = |line: &&Line| line.room.is_none() || line.room.as_deref() == Some(room);
    let mut out: Vec<(&Line, Vec<&str>)> = Vec::new();
    let says = |out: &[(&Line, Vec<&str>)], cases: &[LineCase]| out.iter().any(|(line, _)| cases.contains(&line.case));
    for case in AT_FIELD {
        let all: Vec<&Line> = lines.iter().filter(here).filter(|line| line.case == *case).collect();
        let Some(first) = all.first() else { continue };
        // Nothing goes out here, or nothing encrypted: then it does not matter how others stand.
        let nothing_goes = says(&out, &[LineCase::NoKeyHere, LineCase::NotSentHere]);
        let of_some = matches!(case, LineCase::NotLockedHere | LineCase::NotLocked);
        if nothing_goes || of_some && says(&out, &[LineCase::NotLockedYet, LineCase::NotLockedHere]) {
            continue;
        }
        let mut names: Vec<&str> = all.iter().map(|line| line.who.as_str()).filter(|who| !who.is_empty()).collect();
        names.sort_unstable();
        names.dedup();
        out.push((first, names));
    }
    out
}

/// What stands among the messages of a room, the oldest first. What is about this person stands where
/// everybody of the team writes.
pub fn among<'a>(lines: &'a [Line], room: &str, to_all: bool) -> Vec<&'a Line> {
    let here = |line: &&Line| line.room.as_deref().map_or(to_all, |its| its == room);
    let mut all: Vec<_> = lines.iter().filter(here).filter(|line| line.stands() == Stands::Among).collect();
    all.sort_by_key(|line| line.at_ms);
    all
}

/// The computers of the same person that the server stopped naming. Where a press would trust a new
/// one, that is the reason to call (N-4), so it stands with the button.
pub fn not_named_any_more<'a>(lines: &'a [Line], of: &Line) -> Vec<&'a Line> {
    let mut all: Vec<&Line> = Vec::new();
    for line in lines.iter().filter(|line| line.case == LineCase::ComputerNotNamed) {
        let is_theirs = of.is_theirs() && line.account.is_some() && line.account == of.account;
        if is_theirs && all.iter().all(|other| other.device != line.device) {
            all.push(line);
        }
    }
    all
}

/// Whether something about this very computer holds back what is written here. Then no message is on its
/// way, and it waits for nobody else's computer.
pub fn holds_back(lines: &[Line]) -> bool {
    use LineCase::{KeyLost, KeyUnreadable, ListUnreadable, NoKeyHere, NotSentHere};
    lines.iter().any(|line| matches!(line.case, KeyLost | KeyUnreadable | ListUnreadable | NoKeyHere | NotSentHere))
}

/// Why a message waits for somebody, where it is not that their computer is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Waits {
    ForTheirComputer,
    ForAConfirmation,
    ForAnUpdate,
    /// Nothing is sent to a computer whose key is another one than before.
    ForTheKnownKey,
    /// Nothing is sent to a computer that the server does not name.
    ForTheServersList,
}

/// Of several reasons the one that somebody can do something about, the gravest first.
/// One that a new computer waits for beside an earlier one is not here: the earlier one gets messages,
/// so it is off.
pub fn waits_for(lines: &[Line], account: &str) -> Waits {
    let has =
        |cases: &[LineCase]| lines.iter().any(|line| line.account.as_deref() == Some(account) && cases.contains(&line.case));
    let new = [LineCase::NewComputerAlone, LineCase::FirstKeyLate, LineCase::OtherAccount];
    match () {
        () if has(&[LineCase::OtherKey]) => Waits::ForTheKnownKey,
        () if has(&new) => Waits::ForAConfirmation,
        () if has(&[LineCase::NoKey]) => Waits::ForAnUpdate,
        () if has(&[LineCase::ComputerNotNamed]) => Waits::ForTheServersList,
        () => Waits::ForTheirComputer,
    }
}

// ---- the list in the settings ----

/// The people with their computers, this person first. Whoever is named twice stands there once.
pub fn people(own: Vec<KnownPerson>, team: Vec<KnownPerson>) -> Vec<KnownPerson> {
    let mut out: Vec<KnownPerson> = Vec::new();
    for person in own.into_iter().chain(team) {
        if out.iter().any(|known| known.account == person.account) {
            continue;
        }
        let called = |computer: KnownComputer| KnownComputer {
            name: name(&computer.name),
            before: computer.before.as_deref().map(name).filter(|before| !before.is_empty()),
            ..computer
        };
        let computers = person.computers.into_iter().map(called).collect();
        out.push(KnownPerson { login: name(&person.login), computers, account: person.account });
    }
    out
}

/// How a computer is known, in plain words.
pub fn known_words(known: KnownBy) -> &'static str {
    match known {
        KnownBy::FirstSight => "sealed.known_first",
        KnownBy::Code => "sealed.known_code",
        KnownBy::Introduced => "sealed.known_introduced",
        KnownBy::Press => "sealed.known_press",
        KnownBy::Gone => "sealed.known_gone",
        KnownBy::NotConfirmed => "sealed.known_not",
    }
}

/// The same where a code was to be shown or typed. Nothing was to be sent there.
pub fn refused_code(code: &str) -> Option<&'static str> {
    if code == "not_linked" { Some("sealed.code_not_linked") } else { refused(code) }
}

/// The codes of `conversation-10` with which a message, a press or a code is refused, and their words.
pub fn refused(code: &str) -> Option<&'static str> {
    Some(match code {
        "key_unreadable" => "sealed.key_unreadable",
        "key_lost" => "sealed.key_lost",
        "not_confirmed" => "sealed.not_confirmed",
        "reader_too_old" => "sealed.reader_too_old",
        "too_many_computers" => "sealed.too_many_computers",
        "code_not_accepted" => "sealed.code_not_accepted",
        "computer_not_confirmable" => "sealed.not_confirmable",
        "computer_not_saved" => "sealed.not_saved",
        "key_not_kept" => "sealed.key_not_kept",
        "nobody_to_compare" => "sealed.nobody_to_compare",
        "other_person" => "sealed.other_person",
        "person_not_known" => "sealed.person_not_known",
        "list_unreadable" => "sealed.list_unreadable",
        _ => return None,
    })
}
