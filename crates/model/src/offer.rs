//! A command that somebody gives to their team (`conversation-11`): its instructions, as one to
//! four messages that every reader can read, and what a reader here has of it. It calls nothing and
//! does nothing before somebody has read it and turned it on.
use serde::{Deserialize, Serialize};
use weavr_types::shown_text;

use crate::talk::{LONGEST, Message, TeamCommand, command_name};
use crate::text::printable;

pub const MOST_PARTS: usize = 4;
/// So much of the text is in one message. The rest of it is for the sentence and the last line. It is
/// the same for everybody, so that a text that is given again is cut at the same places.
const ROOM: usize = 7 * 1024 + 512;
/// How much a text can have. One with many words that begin with a slash has a little less room.
pub const MOST: usize = MOST_PARTS * ROOM;
const FORMAT: &str = "weavr-command 1";
/// So many files that a text names are told to its maker.
const NAMED: usize = 3;

/// Where a command came from that a teammate gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Origin {
    pub team: String,
    pub login: String,
    /// Not known if it came without being encrypted.
    #[serde(default)]
    pub account: Option<String>,
    /// The id of the text that was read and accepted.
    pub offer: String,
}

impl Origin {
    /// Whether both came from one maker, to one team.
    pub fn is_of_one_maker(&self, other: &Origin) -> bool {
        self.team == other.team && is_one((&self.account, &self.login), (&other.account, &other.login))
    }
}

/// One message of an offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub id: String,
    pub number: usize,
    pub of: usize,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotGiven {
    Empty,
    /// By so many bytes.
    TooLong(usize),
    /// A reader would get another text than this one.
    Changed,
}

/// All that is here of one text that somebody gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub name: String,
    pub id: String,
    pub team: String,
    pub login: String,
    pub account: Option<String>,
    pub mine: bool,
    /// Any part of it came without being encrypted.
    pub not_locked: bool,
    pub at_ms: i64,
    /// The messages that it is made of; it stands at the place of the first. The same text given
    /// before is not among them, and is not shown.
    pub messages: Vec<String>,
    /// The maker gave no later one.
    pub is_newest: bool,
    parts: Vec<Option<String>>,
}

/// What an offer is for the person here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Mine,
    /// Its maker gave another text since.
    Older,
    Missing,
    New,
    /// An earlier text of it is on.
    Changed,
    On,
}

impl Offer {
    pub fn origin(&self) -> Origin {
        let (team, login, account) = (self.team.clone(), self.login.clone(), self.account.clone());
        Origin { team, login, account, offer: self.id.clone() }
    }

    pub fn of(&self) -> usize {
        self.parts.len()
    }

    /// So many of its messages are here.
    pub fn have(&self) -> usize {
        self.parts.iter().flatten().count()
    }

    /// The whole text, once all of it is here and fits together.
    pub fn text(&self) -> Option<String> {
        let parts: Option<Vec<&str>> = self.parts.iter().map(Option::as_deref).collect();
        parts.map(|parts| parts.concat()).filter(|text| id_of(text) == self.id)
    }

    fn is_same(&self, command: &TeamCommand) -> bool {
        command.name.eq_ignore_ascii_case(&self.name)
            && command.from.as_ref().is_some_and(|from| from.is_of_one_maker(&self.origin()))
    }

    pub fn standing(&self, commands: &[TeamCommand]) -> Standing {
        let on = commands.iter().find(|c| self.is_same(c)).and_then(|c| c.from.as_ref());
        match on {
            _ if self.mine => Standing::Mine,
            _ if !self.is_newest => Standing::Older,
            Some(from) if from.offer == self.id => Standing::On,
            _ if self.text().is_none() => Standing::Missing,
            Some(_) => Standing::Changed,
            None => Standing::New,
        }
    }

    /// Which command it takes the place of once it is accepted, or the one that is in its way: a
    /// person has one of a name.
    pub fn place<'a>(&self, commands: &'a [TeamCommand]) -> Result<Option<usize>, &'a TeamCommand> {
        match commands.iter().enumerate().find(|(_, c)| c.name.eq_ignore_ascii_case(&self.name)) {
            Some((_, other)) if !self.is_same(other) => Err(other),
            there => Ok(there.map(|(at, _)| at)),
        }
    }
}

/// Whether a message is new to its reader. An offer is one thing, however many messages it has.
pub fn is_news(m: &Message) -> bool {
    m.unread && part(m).is_none_or(|part| part.number == 1)
}

/// Whether two are one person: by their account, or by the login where one has none.
fn is_one(a: (&Option<String>, &str), b: (&Option<String>, &str)) -> bool {
    match (a.0, b.0) {
        (Some(a), Some(b)) => a == b,
        _ => a.1.eq_ignore_ascii_case(b.1),
    }
}

/// Keeps the parts of one text together and finds a joint that does not fit. It proves nothing to
/// a reader about the maker: FNV-1a, which anybody can match on purpose.
fn id_of(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// The text as every reader gets it.
pub fn clean(text: &str) -> String {
    printable(&shown_text(text))
}

/// The messages that give this text to a team, with a sentence before each for whoever reads them in
/// an app that does not know them.
pub fn written(name: &str, text: &str, sentence: impl Fn(usize, usize) -> String) -> Result<Vec<String>, NotGiven> {
    let text = clean(text);
    if text.trim().is_empty() {
        return Err(NotGiven::Empty);
    }
    let parts = cut(&text);
    if parts.len() > MOST_PARTS {
        let whole: usize = parts.iter().map(String::len).sum();
        return Err(NotGiven::TooLong(whole.saturating_sub(MOST).max(1)));
    }
    let (id, of) = (id_of(&text), parts.len());
    let one = |(n, part): (usize, &String)| format!("{}\n\n{part}\n\n{FORMAT} {name} {}/{of} {id}", sentence(n + 1, of), n + 1);
    let all: Vec<String> = parts.iter().enumerate().map(one).collect();
    // Read once as a reader does: what they accept has to be what its maker saw.
    let read = |m: &String| read(&clean(m.trim())).filter(|part| m.len() <= LONGEST && part.name == name).map(|part| part.text);
    let arrives = all.iter().map(read).collect::<Option<Vec<_>>>().is_some_and(|parts| parts.concat() == text);
    if arrives { Ok(all) } else { Err(NotGiven::Changed) }
}

/// Pieces that fit into a message. A slash that begins a word gets a sign before it, so that an app
/// from before finds no command there; `whole` takes it away again.
fn cut(text: &str) -> Vec<String> {
    let (mut all, mut part, mut begins) = (Vec::new(), String::new(), true);
    for c in text.chars() {
        // At most a character and the sign before it.
        if part.len() + c.len_utf8() + usize::from(c == '/') > ROOM {
            all.push(std::mem::take(&mut part));
            begins = true;
        }
        if c == '/' && begins {
            part.push('\\');
        }
        part.push(c);
        begins = c.is_whitespace() || begins && c == '\\';
    }
    all.push(part);
    all
}

fn whole(part: &str) -> String {
    let (mut out, mut begins) = (String::with_capacity(part.len()), true);
    for c in part.chars() {
        if c == '/' && begins && out.ends_with('\\') {
            out.pop();
        }
        out.push(c);
        begins = c.is_whitespace() || begins && c == '\\';
    }
    out
}

/// What a message is of an offer. Only in the room of a team; everything else stays a message.
pub fn part(m: &Message) -> Option<Part> {
    read(&m.text).filter(|_| m.to_all())
}

fn read(text: &str) -> Option<Part> {
    let (rest, last) = text.rsplit_once("\n\n")?;
    let mut words = last.strip_prefix(FORMAT)?.strip_prefix(' ')?.split(' ');
    let (name, count, id) = (words.next()?, words.next()?, words.next()?);
    let (_, text) = rest.split_once("\n\n")?;
    let (number, of) = (1..=MOST_PARTS)
        .flat_map(|of| (1..=of).map(move |number| (number, of)))
        .find(|(number, of)| count == format!("{number}/{of}"))?;
    let is_id = id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let is_whole = is_id && words.next().is_none() && command_name(name).as_deref() == Some(name);
    is_whole.then(|| Part { name: name.into(), id: id.into(), number, of, text: whole(text) })
}

/// The offers among the messages, in the order of their places.
pub fn offers(messages: &[Message]) -> Vec<Offer> {
    let mut all: Vec<(Offer, Vec<Option<&Message>>)> = Vec::new();
    for (m, part) in messages.iter().filter_map(|m| Some((m, part(m)?))) {
        let is_its = |o: &Offer| {
            let same = (&o.team, &o.name, &o.id, o.of(), o.mine) == (&m.team, &part.name, &part.id, part.of, m.mine);
            same && o.account == m.account && o.login == m.login
        };
        let at = all.iter().position(|(o, _)| is_its(o)).unwrap_or_else(|| {
            let offer = Offer {
                name: part.name.clone(),
                id: part.id.clone(),
                team: m.team.clone(),
                login: m.login.clone(),
                account: m.account.clone(),
                mine: m.mine,
                not_locked: false,
                at_ms: m.at_ms,
                messages: Vec::new(),
                is_newest: true,
                parts: vec![None; part.of],
            };
            all.push((offer, vec![None; part.of]));
            all.len() - 1
        });
        let (offer, from) = &mut all[at];
        // Given again it has another place, and there the text is the same.
        if from[part.number - 1].is_none_or(|before| before.at_ms <= m.at_ms) {
            from[part.number - 1] = Some(m);
            offer.parts[part.number - 1] = Some(part.text);
        }
        offer.at_ms = offer.at_ms.max(m.at_ms);
    }
    let mut all: Vec<Offer> = all.into_iter().map(|(offer, from)| stands(offer, &from)).collect();
    // Of two that say the same time the one that stands below is the later one.
    let is_later = |(m, a): (usize, &Offer), (n, b): (usize, &Offer)| {
        let same = a.team == b.team && a.mine == b.mine && a.name.eq_ignore_ascii_case(&b.name);
        same && is_one((&a.account, &a.login), (&b.account, &b.login)) && (a.at_ms, m) > (b.at_ms, n)
    };
    let newest: Vec<bool> =
        all.iter().enumerate().map(|offer| !all.iter().enumerate().any(|other| is_later(other, offer))).collect();
    all.iter_mut().zip(newest).for_each(|(offer, newest)| offer.is_newest = newest);
    all
}

fn stands(offer: Offer, from: &[Option<&Message>]) -> Offer {
    let not_locked = from.iter().flatten().any(|m| m.not_locked);
    let messages = from.iter().flatten().map(|m| m.id.clone()).collect();
    Offer { not_locked, messages, ..offer }
}

/// Files that a text seems to name. They do not go with it.
pub fn other_files(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let word = word.trim_matches(|c: char| "()[]{}<>\"'`*_,;:!?\u{201c}\u{201d}".contains(c)).trim_end_matches('.');
        if out.len() < NAMED && is_file(word) && !out.iter().any(|named| named == word) {
            out.push(word.to_owned());
        }
    }
    out
}

/// As a person would take it: a path from somewhere, or a name with an ending that files have.
fn is_file(word: &str) -> bool {
    if word.contains("://") || word.contains('@') {
        return false;
    }
    let mut letters = word.chars();
    let drive = letters.next().is_some_and(|c| c.is_ascii_alphabetic()) && letters.next() == Some(':');
    let from = ["~", ".", ".."].iter().any(|from| {
        let rest = word.strip_prefix(from).and_then(|rest| rest.strip_prefix(['/', '\\']));
        rest.is_some_and(|rest| !rest.is_empty())
    });
    let ending = word.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase());
    from || drive && word.len() > 3 || ending.is_some_and(|ending| ENDINGS.contains(&&*ending))
}

const ENDINGS: [&str; 40] = [
    "c", "cfg", "conf", "cpp", "cs", "css", "csv", "dart", "docx", "env", "go", "h", "html", "ini", "java", "js", "json", "jsx",
    "key", "kt", "lock", "log", "md", "pdf", "pem", "php", "ps1", "py", "rb", "rs", "sh", "sql", "swift", "toml", "ts", "tsx",
    "txt", "xml", "yaml", "yml",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::called;
    use weavr_client::TalkState;

    fn message(login: &str, n: usize, text: &str) -> Message {
        Message {
            id: format!("{login} {n}"),
            sent_id: format!("{n}"),
            account: Some(format!("acc_{login}")),
            team: "team_1".into(),
            room: "team_1".into(),
            login: login.into(),
            mine: false,
            text: text.into(),
            at_ms: n as i64,
            unread: true,
            state: TalkState::Sent,
            waits_for: Vec::new(),
            written_on: None,
            not_locked: false,
            may_run: None,
            left: Vec::new(),
            sign: None,
        }
    }

    fn sentence(n: usize, of: usize) -> String {
        format!("Here is the command \"review\" for the team. ({n} of {of})")
    }

    fn give(login: &str, from: usize, name: &str, text: &str) -> Vec<Message> {
        let texts = written(name, text, sentence).unwrap_or_default();
        assert!(!texts.is_empty());
        // What a service does with every message.
        texts.iter().enumerate().map(|(n, text)| message(login, from + n, &printable(shown_text(text).trim()))).collect()
    }

    fn accepted(offer: &Offer) -> TeamCommand {
        TeamCommand {
            name: offer.name.clone(),
            skill: "C:/skills/review.md".into(),
            to: None,
            shown: true,
            by_itself: false,
            from: Some(offer.origin()),
        }
    }

    /// AC-1.
    #[test]
    fn what_is_given_arrives_unchanged() {
        let long = |piece: &str, bytes: usize| piece.repeat(bytes / piece.len());
        let texts = [
            "Read the change.".to_owned(),
            "\n\n  /review\n\\/x \\\\/y a/b /\n\n\tsee C:\\shop \\ \\\\\n\n".to_owned(),
            "weavr-command 1 review 1/1 0123456789abcdef".to_owned(),
            long("ş😀e\u{301}❤\u{fe0f} ", 3 * ROOM),
            long("\\/", MOST - MOST / 3),
            long("a/", 2 * ROOM + 1),
            long("x", MOST),
        ];
        for text in texts {
            let mut messages = give("osman", 1, "review", &text);
            assert_eq!(messages.len(), text_parts(&text), "{} bytes", text.len());
            messages.reverse();
            let all = offers(&messages);
            assert_eq!(all.len(), 1);
            assert!(all[0].text().as_deref() == Some(&*text), "{} bytes", text.len());
        }
    }

    fn text_parts(text: &str) -> usize {
        written("review", text, sentence).map_or(0, |parts| parts.len())
    }

    #[test]
    fn what_cannot_be_seen_is_not_given() {
        let offer = &offers(&give("osman", 1, "review", "a\r\nb\u{202e}c\u{200b}\u{1b}[2J"))[0];
        assert_eq!(offer.text().as_deref(), Some("a\nbc[2J"));
    }

    /// AC-2.
    #[test]
    fn an_offer_calls_no_command() {
        let own = TeamCommand { from: None, ..accepted(&offers(&give("osman", 1, "review", "x"))[0]) };
        let text = "@deniz @all /review, then \\/review\n/review".to_owned() + &"a/review ".repeat(2000);
        for m in give("osman", 1, "review", &text) {
            assert!(!m.text.split_whitespace().any(|word| word.starts_with('/')), "for an app from before");
            assert_eq!(called(&m, &["deniz"], std::slice::from_ref(&own)), None);
            assert!(!m.is_for(&["deniz"]), "a name in it is no name for anybody");
        }
    }

    /// Also one that was not made by this app and leaves its slashes as they are.
    #[test]
    fn a_call_inside_an_offer_is_none() {
        let own = TeamCommand { from: None, ..accepted(&offers(&give("osman", 1, "review", "x"))[0]) };
        let text = "Words\n\n@deniz /review\n\nweavr-command 1 deploy 1/2 0123456789abcdef";
        for mine in [false, true] {
            let calls = |text: &str| {
                let m = Message { mine, ..message("osman", 1, text) };
                called(&m, &["deniz"], std::slice::from_ref(&own)).is_some()
            };
            assert!(!calls(text) && calls(&text.replace("1/2", "1/9")));
        }
    }

    /// AC-3.
    #[test]
    fn nearly_an_offer_is_a_message() {
        let good = "Words\n\ntext\n\nweavr-command 1 review 1/2 0123456789abcdef";
        let read = |text: &str| part(&message("osman", 1, text));
        let whole = Part { name: "review".into(), id: "0123456789abcdef".into(), number: 1, of: 2, text: "text".into() };
        assert_eq!(read(good), Some(whole));
        for (from, to) in [
            ("command 1", "command 2"),
            ("weavr-", "Weavr-"),
            ("review", "re/view"),
            ("review", "/review"),
            ("1/2", "0/2"),
            ("1/2", "3/2"),
            ("1/2", "1/5"),
            ("1/2", "+1/2"),
            ("abcdef", "abcde"),
            ("abcdef", "ABCDEF"),
            ("abcdef", "abcdef more"),
            ("abcdef", "abcdef\nmore"),
            ("text\n\n", "text\n"),
            ("Words\n\ntext\n\n", ""),
        ] {
            assert_eq!(read(&good.replacen(from, to, 1)), None, "{from:?} {to:?}");
        }
        assert_eq!(part(&Message { room: "acc_osman".into(), ..message("osman", 1, good) }), None, "a room of two");
    }

    /// AC-4.
    #[test]
    fn a_text_that_needs_a_fifth_message_is_not_given() {
        assert_eq!(written("review", &"x".repeat(MOST + 7), sentence), Err(NotGiven::TooLong(7)));
        assert!(matches!(written("review", &"/ ".repeat(MOST / 2), sentence), Err(NotGiven::TooLong(_))));
        assert_eq!(written("review", " \n\u{200b}", sentence), Err(NotGiven::Empty));
        assert_eq!(written("review", "text", |_, _| "\n\n".into()), Err(NotGiven::Changed));
        let most = written(&"n".repeat(32), &"x".repeat(MOST), |_, _| "ş".repeat(150));
        assert!(most.is_ok_and(|all| all.len() == MOST_PARTS && all.iter().all(|m| m.len() <= LONGEST)));
    }

    /// AC-5.
    #[test]
    fn parts_of_two_are_never_joined() {
        let long = "x".repeat(ROOM + 1);
        let whole = give("osman", 1, "review", &long);
        let others = [
            Message { account: Some("acc_mert".into()), ..whole[1].clone() },
            Message { team: "team_2".into(), room: "team_2".into(), ..whole[1].clone() },
            give("osman", 2, "review", &format!("{long}y")).remove(1),
            give("osman", 2, "deploy", &long).remove(1),
        ];
        for other in others {
            let all = offers(&[whole[0].clone(), other]);
            assert_eq!(all.len(), 2);
            assert!(all.iter().all(|offer| offer.text().is_none() && offer.standing(&[]) != Standing::New));
        }
        let half = &offers(&whole[..1])[0];
        assert_eq!((half.standing(&[]), half.have(), half.of()), (Standing::Missing, 1, 2));
        // A maker who sends another part under the same id gives no text at all.
        let forged = Message { text: whole[1].text.replacen("\n\nx", "\n\ny", 1), at_ms: 9, ..whole[1].clone() };
        assert_eq!(offers(&[whole[0].clone(), whole[1].clone(), forged])[0].text(), None);
    }

    #[test]
    fn the_same_given_again_is_one_and_stands_at_the_new_place() {
        let long = "x".repeat(ROOM + 1);
        let all = [give("osman", 1, "review", &long), give("osman", 5, "review", &long)].concat();
        let offers = offers(&all);
        assert_eq!(offers.len(), 1);
        assert_eq!(offers[0].messages, ["osman 5", "osman 6"]);
        assert!(offers[0].text().is_some());
    }

    #[test]
    fn an_offer_is_one_piece_of_news() {
        let mut all = give("osman", 1, "review", &"x".repeat(MOST));
        all.push(message("elif", 9, "hi"));
        assert_eq!(all.iter().filter(|m| is_news(m)).count(), 2);
        all.iter_mut().for_each(|m| m.unread = false);
        assert!(!all.iter().any(is_news));
    }

    /// AC-7 and AC-9, as far as they are decided here.
    #[test]
    fn a_new_text_waits_and_somebody_elses_takes_no_place() {
        let (first, second) = (give("osman", 1, "review", "one"), give("osman", 2, "Review", "two"));
        let one = offers(&first).remove(0);
        assert_eq!((one.standing(&[]), one.place(&[])), (Standing::New, Ok(None)));
        let on = [accepted(&one)];
        assert_eq!(one.standing(&on), Standing::On);
        let both = offers(&[first.clone(), second.clone()].concat());
        assert_eq!(both.iter().map(|o| o.standing(&on)).collect::<Vec<_>>(), [Standing::Older, Standing::Changed]);
        assert_eq!(both[1].place(&on), Ok(Some(0)));
        let at_once: Vec<Message> = [first, second].concat().into_iter().map(|m| Message { at_ms: 1, ..m }).collect();
        assert_eq!(offers(&at_once).iter().map(|o| o.is_newest).collect::<Vec<_>>(), [false, true]);
        let theirs = offers(&give("mert", 3, "review", "one")).remove(0);
        assert_eq!(theirs.standing(&on), Standing::New);
        assert_eq!(theirs.place(&on), Err(&on[0]));
        let own = [TeamCommand { from: None, ..on[0].clone() }];
        assert_eq!(one.place(&own), Err(&own[0]));
        let elsewhere = Offer { team: "team_2".into(), ..one.clone() };
        assert_eq!(elsewhere.place(&on), Err(&on[0]), "the same maker in another team");
        // Without an account the login decides, and with two it does not.
        let open = Offer { account: None, login: "Osman".into(), ..one.clone() };
        assert_eq!(open.place(&on), Ok(Some(0)));
        let other = Offer { account: Some("acc_9".into()), ..one.clone() };
        assert_eq!(other.place(&on), Err(&on[0]));
        assert_eq!(Offer { mine: true, ..one }.standing(&on), Standing::Mine);
    }

    /// AC-8 and AC-10.
    #[test]
    fn a_teammates_command_waits_for_a_press_and_stays_in_its_team() {
        let offer = offers(&give("osman", 1, "review", "x")).remove(0);
        let place = crate::talk::Place { project: "shop".into(), name: "api".into() };
        let command = TeamCommand { by_itself: true, to: Some(place), ..accepted(&offer) };
        assert!(!command.goes_alone());
        let read: Option<TeamCommand> = serde_json::to_string(&command).ok().and_then(|s| serde_json::from_str(&s).ok());
        assert_eq!(read.as_ref(), Some(&command));
        let commands = [command];
        let call = message("mert", 2, "@deniz /review");
        assert!(called(&call, &["deniz"], &commands).is_some());
        let elsewhere = Message { team: "team_2".into(), room: "team_2".into(), ..call };
        assert!(called(&elsewhere, &["deniz"], &commands).is_none());
        assert_eq!(crate::talk::shown_names(&commands), ["review"]);
        let hidden = [TeamCommand { shown: false, ..commands[0].clone() }];
        assert!(crate::talk::shown_names(&hidden).is_empty());
        let room = |team: &str| {
            let (id, name) = (team.to_owned(), "Shop".into());
            crate::talk::Room { team: id.clone(), id, name, to_all: true, unread: 0, is_unknown: false }
        };
        let me = crate::talk::Person { account: "acc_deniz".into(), login: "deniz".into() };
        let offered = |team: &str| crate::writing::shown_in(&room(team), &[], &me, &[], &commands).len();
        assert_eq!((offered("team_1"), offered("team_2")), (1, 0), "in the list after a slash");
    }

    /// AC-11.
    #[test]
    fn files_that_a_text_names_are_found() {
        let named = |text: &str| other_files(text);
        assert_eq!(named("Follow `docs/rules.md`, (C:\\shop\\a.txt) and docs/rules.md."), ["docs/rules.md", "C:\\shop\\a.txt"]);
        assert_eq!(named("~/notes ./x ../y"), ["~/notes", "./x", "../y"]);
        assert_eq!(named("the keys in .env"), [".env"]);
        assert_eq!(named("a.md b.md c.md d.md").len(), NAMED);
        assert!(named("e.g. and/or 1.0.39 /review https://example.com/a.md me@b.example @all / . ... 3/4").is_empty());
    }
}
