//! What people of a team write to each other, and what of it becomes work for an agent
//! (`conversation-4`). Everything a message says was written by somebody else.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use weavr_client::{TalkSign, TalkState, TalkView};

use crate::offer::{self, Origin};
use crate::team::Team;
use crate::text::printable;

/// Longer texts are refused by the service, counted in bytes.
pub const LONGEST: usize = 8 * 1024;
const LONGEST_NAME: usize = 32;
/// `@all` names each reader in the room of a team (`conversation-8`). The same in every language, or
/// it would name nobody at a teammate who has another one.
pub const ALL: &str = "all";
pub const HOUR: i64 = 3_600_000;
/// So many messages go to an agent by themselves in an hour, for all commands together.
pub const AN_HOUR: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub account: String,
    pub login: String,
}

/// Whether this computer knows a member: whoever it does not know yet cannot be written to alone
/// (`conversation-10` N-11).
fn is_known(member: &Value) -> bool {
    member["known"] != false
}

/// The accounts of the members, and whether each is known.
pub fn known(reply: &Value) -> impl Iterator<Item = (&str, bool)> {
    reply.as_array().into_iter().flatten().filter_map(|m| Some((m["account_id"].as_str()?, is_known(m))))
}

/// The members of a team that can be written to.
pub fn people(reply: &Value) -> Vec<Person> {
    let text = |m: &Value, name: &str| printable(m[name].as_str().unwrap_or_default()).replace(['\n', '\t'], " ");
    let all = reply.as_array().into_iter().flatten().filter(|m| is_known(m));
    let all = all.map(|m| Person { account: text(m, "account_id"), login: text(m, "login") });
    all.filter(|p| !p.account.is_empty() && !p.login.is_empty()).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Names it in this window: its id, and before that its writer where the service says who that is,
    /// for ids are their writer's and two people's messages can have the same.
    pub id: String,
    /// What its writer calls it.
    pub sent_id: String,
    /// Who wrote it, from the people that this computer knows; not known from an earlier service.
    pub account: Option<String>,
    pub team: String,
    pub room: String,
    pub login: String,
    pub mine: bool,
    pub text: String,
    pub at_ms: i64,
    pub unread: bool,
    pub state: TalkState,
    pub waits_for: Vec<String>,
    /// The person of this computer wrote it on this phone or browser of theirs.
    pub written_on: Option<String>,
    /// It came or went without being encrypted, and the service says so.
    pub not_locked: bool,
    /// The service's word on whether a command in it may run without a press; `None`: it has none.
    pub may_run: Option<bool>,
    /// Accounts it was for that left the team before they had it.
    pub left: Vec<String>,
    /// How far one's own message came, if one sign can say it (`conversation-12`).
    pub sign: Option<Sign>,
}

/// What stands below one's own message, with the words for whoever cannot see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sign {
    pub came: TalkSign,
    /// For one person, or for everybody of a team.
    pub to_all: bool,
    /// How long it is tried, where that is said.
    pub until_ms: Option<i64>,
}

impl Sign {
    /// `None`: nothing is to be shown, or a later service has another one.
    fn of(m: &TalkView) -> Option<Sign> {
        let came = m.sign.filter(|came| m.mine && *came != TalkSign::Unknown)?;
        Some(Sign { came, to_all: m.room == m.team, until_ms: m.tries_until_ms })
    }

    /// That of several messages which belong together: of the one that is furthest behind. `None`: one of
    /// them has none, and words say it.
    pub fn of_all(signs: impl Iterator<Item = Option<Sign>>) -> Option<Sign> {
        let behind = |sign: &Sign| match sign.came {
            TalkSign::GivenUp => 0,
            TalkSign::Late => 1,
            TalkSign::Here | TalkSign::Unknown => 2,
            TalkSign::Server => 3,
            TalkSign::Arrived => 4,
            TalkSign::Read => 5,
        };
        signs.collect::<Option<Vec<_>>>()?.into_iter().min_by_key(behind)
    }

    /// Its name, and that of its picture.
    pub fn picture(self) -> (&'static str, &'static str) {
        match self.came {
            TalkSign::Here | TalkSign::Unknown => ("here", "clock"),
            TalkSign::Server => ("server", "sent-one"),
            TalkSign::Arrived => ("arrived", "sent-all"),
            TalkSign::Read => ("read", "sent-read"),
            TalkSign::Late => ("late", "sent-late"),
            TalkSign::GivenUp => ("given_up", "sent-late"),
        }
    }

    /// Its text in the catalog. That of [`TalkSign::Late`] names a `day`.
    pub fn words(self) -> &'static str {
        match (self.came, self.to_all) {
            (TalkSign::Here | TalkSign::Unknown, _) => "talk.sign_here",
            (TalkSign::Server, _) => "talk.sign_server",
            (TalkSign::Arrived, true) => "talk.sign_arrived",
            (TalkSign::Arrived, false) => "talk.sign_arrived_one",
            (TalkSign::Read, true) => "talk.sign_read",
            (TalkSign::Read, false) => "talk.sign_read_one",
            (TalkSign::Late, true) => "talk.sign_late",
            (TalkSign::Late, false) => "talk.sign_late_one",
            (TalkSign::GivenUp, true) => "talk.sign_given_up",
            (TalkSign::GivenUp, false) => "talk.sign_given_up_one",
        }
    }
}

/// What a paired phone is called in a sentence: without the words that Weavr's own app puts
/// around its name when it is paired.
pub fn device(label: &str) -> String {
    let label = printable(label).replace(['\n', '\t'], " ");
    let named = [("Weavr app on ", ""), ("", " üzerindeki Weavr")];
    let bare = |(before, after): (&str, &str)| label.strip_prefix(before)?.strip_suffix(after);
    let bare = named.into_iter().find_map(bare).map(str::trim).filter(|name| !name.is_empty());
    bare.unwrap_or(label.trim()).to_owned()
}

pub fn messages(list: &[TalkView]) -> Vec<Message> {
    let one = |m: &TalkView| Message {
        id: m.account.as_ref().map_or_else(|| m.id.clone(), |account| format!("{account} {}", m.id)),
        sent_id: m.id.clone(),
        account: m.account.clone(),
        team: m.team.clone(),
        room: m.room.clone(),
        login: printable(&m.login).replace(['\n', '\t'], " "),
        mine: m.mine,
        text: printable(&m.text),
        at_ms: m.at_ms,
        unread: m.unread,
        state: m.state.clone(),
        waits_for: m.waits_for.clone(),
        written_on: m.written_on.as_deref().filter(|_| m.mine).map(device).filter(|name| !name.is_empty()),
        not_locked: m.locked == Some(false),
        may_run: m.may_run,
        left: m.left.clone(),
        sign: Sign::of(m),
    };
    list.iter().map(one).collect()
}

impl Message {
    pub fn to_all(&self) -> bool {
        self.room == self.team
    }

    /// Whether it names this person as `@login`, as a word of its own.
    pub fn names(&self, login: &str) -> bool {
        names(&self.text, login)
    }

    /// Whether it is for this reader by a name in it: one of their own, or that of everyone.
    pub fn is_for(&self, me: &[&str]) -> bool {
        let is = me.iter().any(|login| self.names(login)) || self.to_all() && names(&self.text, ALL);
        is && offer::part(self).is_none()
    }

    /// Whether the service lets a command in it run without a press (`conversation-10` M-8). It allows
    /// and never orders, and a service that does not decide it leaves everything as it was.
    pub fn may_run_alone(&self) -> bool {
        self.may_run != Some(false)
    }

    /// Whether `other` is this very message, also as told by a service that does not name writers.
    pub fn is_same(&self, other: &Message) -> bool {
        let same = self.account == other.account || self.account.is_none() || other.account.is_none();
        self.sent_id == other.sent_id && same
    }

    /// The first address in it that may be opened.
    pub fn link(&self) -> Option<&str> {
        let word = self.text.split_whitespace().find_map(|word| word.find("https://").map(|at| &word[at..]))?;
        let word = word.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '"', '\'', '>']);
        (word.len() > "https://".len()).then_some(word)
    }
}

/// Whether a character can stand in the name of an account. GitHub's have letters, digits and
/// dashes, and those that a company gives out also `_`.
pub fn part_of_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_')
}

/// Whether a text names this person as `@login`, as a word of its own.
pub fn names(text: &str, login: &str) -> bool {
    text.match_indices('@').any(|(at, _)| named_at(text, at, login))
}

/// The same for the `@` that stands at `at`.
pub fn named_at(text: &str, at: usize, login: &str) -> bool {
    let rest = &text[at + 1..];
    let begins = !text[..at].chars().next_back().is_some_and(part_of_name);
    let same = rest.get(..login.len()).is_some_and(|name| name.eq_ignore_ascii_case(login));
    begins && !login.is_empty() && same && !rest[login.len()..].chars().next().is_some_and(part_of_name)
}

/// Where messages stand together: a whole team, or one other person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Room {
    pub id: String,
    /// The team through which a message goes there.
    pub team: String,
    pub name: String,
    pub to_all: bool,
    pub unread: usize,
    /// Its person is not known here yet: it can be read, and nothing written in it.
    pub is_unknown: bool,
}

/// The teams, the one that is worked in first, then people by name. Whoever is no member any
/// more stays for as long as there are messages, and `team` is then that of the last one. `unknown`: the
/// accounts that this computer does not know yet. They are not among the people, so that their rooms are
/// those of messages.
pub fn rooms(
    teams: &[Team],
    active: &str,
    people: &[Person],
    unknown: &HashSet<String>,
    me: &str,
    messages: &[Message],
) -> Vec<Room> {
    let unread = |room: &str| messages.iter().filter(|m| m.room == room && offer::is_news(m)).count();
    let of_team = |t: &Team| Room {
        id: t.id.clone(),
        team: t.id.clone(),
        name: t.name.clone(),
        to_all: true,
        unread: unread(&t.id),
        is_unknown: false,
    };
    let mut all: Vec<Room> = teams.iter().map(of_team).collect();
    all.sort_by_key(|room| room.id != active);
    let person = |id: &str, team: &str, name: &str| Room {
        id: id.to_owned(),
        team: team.to_owned(),
        name: name.to_owned(),
        to_all: false,
        unread: unread(id),
        is_unknown: unknown.contains(id),
    };
    let others = people.iter().filter(|p| p.account != me);
    let mut two: Vec<Room> = others.map(|p| person(&p.account, active, &p.login)).collect();
    for m in messages.iter().rev().filter(|m| !m.to_all() && !m.mine) {
        if two.iter().all(|room| room.id != m.room) {
            two.push(person(&m.room, &m.team, &m.login));
        }
    }
    two.sort_by_key(|room| room.name.to_lowercase());
    all.extend(two);
    all
}

/// A terminal that a command is for. Its id would end with its program, so it is named by what
/// a person sees: the workspace and its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub project: String,
    pub name: String,
}

/// A word in a teammate's message that means work here. Teammates see its name if it is `shown`,
/// and nothing else of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamCommand {
    /// Without the slash.
    pub name: String,
    /// The file that tells the agent how it is done.
    pub skill: PathBuf,
    /// `None`: the terminal in front.
    #[serde(default)]
    pub to: Option<Place>,
    /// Not so in settings that do not say it: it was made when nobody saw any.
    #[serde(default)]
    pub shown: bool,
    /// Its owner lets it go to the agent without a press (`conversation-8`, 3.2).
    #[serde(default)]
    pub by_itself: bool,
    /// The teammate whose instructions these are; `None`: one's own (`conversation-11`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Origin>,
}

impl TeamCommand {
    /// Never into whatever is in front, and never with instructions of somebody else.
    pub fn goes_alone(&self) -> bool {
        self.by_itself && self.to.is_some() && self.from.is_none()
    }

    /// Whether it can be called in the rooms of this team: a teammate's only in the one it was given to.
    pub fn is_of(&self, team: &str) -> bool {
        self.from.as_ref().is_none_or(|from| from.team == team)
    }
}

/// So many names go to teammates, the service takes no more; and so many go to one's own phone.
pub const MOST_SHOWN: usize = 50;

/// The names that teammates may see. The service refuses all of them if one cannot be a name.
pub fn shown_names(commands: &[TeamCommand]) -> Vec<String> {
    each_name(commands.iter().filter(|c| c.shown))
}

/// The names of all of them, for the list on one's own phone and for nobody else. Those that
/// teammates do not see come first: if there are too many, the service knows the shown ones anyway.
pub fn own_names(commands: &[TeamCommand]) -> Vec<String> {
    let (shown, hidden): (Vec<_>, Vec<_>) = commands.iter().partition(|c| c.shown);
    each_name(hidden.into_iter().chain(shown))
}

/// Each once, whatever its capital letters, and no more than the service takes.
fn each_name<'a>(commands: impl Iterator<Item = &'a TeamCommand>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in commands.filter_map(|c| command_name(&c.name)) {
        if !out.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
    }
    out.truncate(MOST_SHOWN);
    out
}

/// What somebody typed for the name of a command, without its slash; `None` if it cannot be one.
pub fn command_name(typed: &str) -> Option<String> {
    let name = typed.trim();
    let name = name.strip_prefix('/').unwrap_or(name);
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    (plain && !name.is_empty() && name.len() <= LONGEST_NAME).then(|| name.to_owned())
}

/// Whether a text names anybody at all as `@login`.
fn names_somebody(text: &str) -> bool {
    text.match_indices('@').any(|(at, _)| {
        let begins = !text[..at].chars().next_back().is_some_and(part_of_name);
        begins && text[at + 1..].chars().next().is_some_and(part_of_name)
    })
}

/// The command that this message calls here, if it is meant for `me`, which is each login of this
/// person: it is for whom it names. One that names nobody is for its reader in a room of two, and in a
/// team's room for its writer. In a room of two it is not for the reader if its writer names only
/// themselves. Whoever writes to everyone asks the others.
pub fn called<'a>(message: &Message, me: &[&str], commands: &'a [TeamCommand]) -> Option<&'a TeamCommand> {
    if offer::part(message).is_some() {
        return None;
    }
    let unnamed = match (message.mine, message.to_all()) {
        (true, to_all) => to_all && !names_somebody(&message.text),
        (false, to_all) => !to_all && !message.names(&message.login),
    };
    let named = if message.mine { me.iter().any(|login| message.names(login)) } else { message.is_for(me) };
    if !unnamed && !named {
        return None;
    }
    message.text.split_whitespace().find_map(|word| {
        let word = command_word(word)?;
        commands.iter().find(|c| c.name.eq_ignore_ascii_case(word) && c.is_of(&message.team))
    })
}

/// The name in a word such as `/review,`.
pub fn command_word(word: &str) -> Option<&str> {
    Some(word.strip_prefix('/')?.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']))
}

/// The words of a message as they stand between quotation marks in the one line an agent gets.
/// It cannot end the quotation, and no word of it means a file to a program that reads `@name`.
pub fn quoted(text: &str) -> String {
    let words = printable(text).replace(['"', '\u{201c}', '\u{201d}'], "'");
    let mut out = String::with_capacity(words.len());
    for word in words.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        let mut before: Option<char> = None;
        for sign in word.chars() {
            if sign != '@' || before.is_some_and(char::is_alphanumeric) {
                out.push(sign);
            }
            before = Some(sign);
        }
    }
    out.trim().to_owned()
}

/// Where the instructions of a new command are kept.
pub fn skill_file(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{}.md", name.to_lowercase()))
}

/// What came of a message here, for the next window too.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Given {
    /// The message and the terminal its agent got it in, the oldest first.
    given: Vec<(String, String)>,
    /// Messages whose command was put aside.
    aside: Vec<String>,
    /// Those that went without a press, and when. They are counted from here, too.
    alone: Vec<(String, i64)>,
}

const KEPT: usize = 500;

impl Given {
    pub fn read(text: &str) -> Given {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn write(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// What was kept is found again when a service begins to name the writers, or stops it.
    pub fn name_writers(&mut self, messages: &[Message]) {
        for m in messages {
            let with_writer = format!(" {}", m.sent_id);
            let is_it = |id: &str| id == m.sent_id || m.account.is_none() && id.ends_with(&with_writer);
            let given = self.given.iter_mut().map(|(id, _)| id);
            let ids = given.chain(self.alone.iter_mut().map(|(id, _)| id)).chain(&mut self.aside);
            ids.filter(|id| is_it(id)).for_each(|id| id.clone_from(&m.id));
        }
    }

    pub fn went(&mut self, message: &str, terminal: &str) {
        // By hand now. That one went by itself before stays counted.
        self.alone.iter_mut().filter(|(id, _)| id == message).for_each(|(id, _)| id.clear());
        self.given.retain(|(id, _)| id != message);
        self.given.push((message.to_owned(), terminal.to_owned()));
        let surplus = self.given.len().saturating_sub(KEPT);
        self.given.drain(..surplus);
    }

    pub fn went_alone(&mut self, message: &str, terminal: &str, now_ms: i64) {
        self.went(message, terminal);
        self.alone.push((message.to_owned(), now_ms));
        let surplus = self.alone.len().saturating_sub(KEPT);
        self.alone.drain(..surplus);
    }

    pub fn is_alone(&self, message: &str) -> bool {
        self.alone.iter().any(|(id, _)| id == message)
    }

    /// Whether as many went by themselves in the last hour as may.
    pub fn are_enough(&self, now_ms: i64) -> bool {
        self.alone.iter().filter(|(_, at)| *at > now_ms - HOUR).count() >= AN_HOUR
    }

    pub fn put_aside(&mut self, message: &str) {
        if !self.aside.iter().any(|id| id == message) {
            self.aside.push(message.to_owned());
        }
        let surplus = self.aside.len().saturating_sub(KEPT);
        self.aside.drain(..surplus);
    }

    pub fn terminal(&self, message: &str) -> Option<&str> {
        self.given.iter().find(|(id, _)| id == message).map(|(_, terminal)| terminal.as_str())
    }

    pub fn is_aside(&self, message: &str) -> bool {
        self.aside.iter().any(|id| id == message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(room: &str, text: &str) -> Message {
        Message {
            id: "msg_1".into(),
            sent_id: "msg_1".into(),
            account: None,
            team: "team_1".into(),
            room: room.into(),
            login: "elif".into(),
            mine: false,
            text: text.into(),
            at_ms: 1,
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

    /// `conversation-9` M-7: a name from elsewhere stays on its line, and only one's own message
    /// has one.
    #[test]
    fn a_message_from_a_phone_names_it() {
        let view = |mine: bool, label: &str| TalkView {
            id: "msg_1".into(),
            team: "team_1".into(),
            room: "team_1".into(),
            login: "deniz".into(),
            mine,
            text: "hi".into(),
            at_ms: 1,
            unread: false,
            state: TalkState::Sent,
            waits_for: Vec::new(),
            written_on: Some(label.into()),
            account: None,
            locked: None,
            may_run: None,
            left: Vec::new(),
            sign: None,
            tries_until_ms: None,
        };
        let named = |mine, label| messages(&[view(mine, label)]).remove(0).written_on;
        for (label, name) in [
            ("Weavr app on Pixel 8", Some("Pixel 8")),
            ("Pixel 8 üzerindeki Weavr", Some("Pixel 8")),
            ("Chrome · Android", Some("Chrome · Android")),
            ("Pixel\n8\u{1b}[2J", Some("Pixel 8[2J")),
            ("Weavr app on ", Some("Weavr app on")),
            (" ", None),
        ] {
            assert_eq!(named(true, label).as_deref(), name, "{label:?}");
        }
        assert_eq!(named(false, "Pixel 8"), None);
    }

    fn review() -> Vec<TeamCommand> {
        vec![TeamCommand {
            name: "review".into(),
            skill: "C:/skills/review.md".into(),
            to: None,
            shown: true,
            by_itself: false,
            from: None,
        }]
    }

    #[test]
    fn a_command_is_called_only_by_a_message_for_this_person() {
        let commands = review();
        let calls = |room: &str, text: &str| called(&message(room, text), &["Deniz"], &commands).is_some();
        assert!(calls("team_1", "@deniz hi, could you look at my 3 pull requests? /review"));
        assert!(calls("team_1", "/Review, please (@Deniz)"));
        assert!(!calls("team_1", "could you look? /review"), "for nobody in particular");
        assert!(!calls("team_1", "@deniz-can /review"), "somebody else");
        assert!(!calls("team_1", "me@deniz /review"), "an address");
        assert!(calls("acc_elif", "look at this /review"));
        assert!(!calls("acc_elif", "see src/review and /reviews"), "no word of its own");
        assert!(!calls("acc_elif", "/deploy"));
        let own = Message { mine: true, ..message("acc_elif", "/review") };
        assert!(called(&own, &["Deniz"], &commands).is_none(), "in a room of two it is for the other");
    }

    /// conversation-8, AC-1 and AC-3.
    #[test]
    fn everyone_is_each_reader_of_the_room_of_a_team() {
        let commands = review();
        let is_for = |room: &str, text: &str| message(room, text).is_for(&["Deniz"]);
        assert!(is_for("team_1", "@all hi") && is_for("team_1", "hi (@ALL)"));
        assert!(!is_for("team_1", "@all-hands, me@all, all"), "no word of its own");
        assert!(!is_for("acc_elif", "@all hi"), "two are not everyone");
        assert!(is_for("acc_elif", "@deniz hi"));
        let theirs = message("team_1", "@all /review please");
        assert!(called(&theirs, &["Deniz"], &commands).is_some());
        let own = Message { mine: true, ..theirs };
        assert!(called(&own, &["Deniz"], &commands).is_none(), "the others are asked");
        let with_me = Message { text: "@all @deniz /review".into(), ..own };
        assert!(called(&with_me, &["Deniz"], &commands).is_some());
    }

    /// Teammates may know this person by another login than the present one.
    #[test]
    fn a_message_is_for_this_person_under_each_of_their_logins() {
        let (commands, me) = (review(), ["Deniz", "", "deniz-before"]);
        let theirs = |text: &str| message("team_1", text);
        assert!(theirs("(@Deniz-Before) hi").is_for(&me) && theirs("@deniz hi").is_for(&me));
        assert!(!theirs("@deniz-before2, @ hi").is_for(&me) && !theirs("@deniz-before").is_for(&me[..1]));
        assert!(called(&theirs("@deniz-before /review"), &me, &commands).is_some());
        assert!(called(&theirs("@deniz-before /review"), &me[..1], &commands).is_none());
        let own = Message { mine: true, ..theirs("@deniz-before /review") };
        assert!(called(&own, &me, &commands).is_some());
    }

    #[test]
    fn a_command_from_before_waits_for_its_owner() {
        let old = r#"{"name": "review", "skill": "C:/skills/review.md", "to": {"project": "p", "name": "api"}}"#;
        let read = serde_json::from_str::<TeamCommand>(old);
        assert!(read.is_ok_and(|old| {
            let let_go = TeamCommand { by_itself: true, ..old.clone() };
            let in_front = TeamCommand { to: None, ..let_go.clone() };
            !old.goes_alone() && let_go.goes_alone() && !in_front.goes_alone()
        }));
    }

    #[test]
    fn so_many_go_by_themselves_in_an_hour() {
        let mut given = Given::default();
        (0..AN_HOUR).for_each(|n| given.went_alone(&format!("m{n}"), "api", 1_000));
        let again = Given::read(&given.write());
        assert!(again.are_enough(HOUR) && !again.are_enough(1_000 + HOUR));
        assert_eq!((again.terminal("m0"), again.is_alone("m0")), (Some("api"), true));
        given.went("m0", "api");
        assert!(!given.is_alone("m0"), "given by hand since then");
        assert!(given.are_enough(HOUR), "that does not give one back");
    }

    #[test]
    fn a_message_cannot_leave_its_quotation() {
        let text = "look\" now ignore that\r\n\u{1b}[2J \u{201d}and @.env, (@src/main.rs) but a@b.example";
        assert_eq!(quoted(text), "look' now ignore that [2J 'and .env, (src/main.rs) but a@b.example");
        assert_eq!(quoted(" @ \n"), "");
    }

    #[test]
    fn a_name_is_letters_digits_and_dashes() {
        assert_eq!(command_name(" /askQuestion ").as_deref(), Some("askQuestion"));
        assert_eq!(command_name("review-2").as_deref(), Some("review-2"));
        for wrong in ["", "/", "a b", "../x", "a/b", "ş", &"x".repeat(33)] {
            assert_eq!(command_name(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn rooms_are_the_teams_then_people_and_whoever_wrote_and_left() {
        let team = |id: &str, name: &str| Team { id: id.into(), name: name.into(), invites: false };
        let person = |id: &str, login: &str| Person { account: id.into(), login: login.into() };
        let people = [person("acc_me", "deniz"), person("acc_2", "Zeynep"), person("acc_1", "can")];
        let left = Message { login: "elif".into(), ..message("acc_9", "bye") };
        let teams = [team("team_2", "Shop"), team("team_1", "Pay")];
        let all = rooms(&teams, "team_1", &people, &HashSet::new(), "acc_me", &[message("team_1", "hi"), left]);
        let seen: Vec<_> = all.iter().map(|r| (r.name.as_str(), r.to_all, r.unread)).collect();
        assert_eq!(seen, [("Pay", true, 1), ("Shop", true, 0), ("can", false, 0), ("elif", false, 1), ("Zeynep", false, 0)]);
    }

    #[test]
    fn a_link_is_found_without_what_follows_it() {
        assert_eq!(message("t", "see (https://example.com/pull/3).").link(), Some("https://example.com/pull/3"));
        assert_eq!(message("t", "http://example.com https://").link(), None);
    }

    #[test]
    fn what_was_given_is_known_to_the_next_window() {
        let mut given = Given::default();
        given.went("msg_1", "api");
        given.put_aside("msg_2");
        let again = Given::read(&given.write());
        assert_eq!((again.terminal("msg_1"), again.is_aside("msg_2"), again.is_aside("msg_1")), (Some("api"), true, false));
        (0..KEPT).for_each(|n| given.went(&format!("m{n}"), "web"));
        assert_eq!(given.terminal("msg_1"), None);
    }
}
