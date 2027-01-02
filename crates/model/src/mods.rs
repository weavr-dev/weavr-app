//! What a mod says about itself: its manifest, the permissions it asks for, and the checks of
//! what it wants to reach (`mods-1`). Nothing here runs anything.
use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::text::{Lang, printable};

/// The version of what mods can say and do.
pub const FORMAT: u32 = 1;
/// The longest line for an agent, in bytes.
const LINE: usize = 4000;
const NAME: usize = 60;
const ABOUT: usize = 400;

/// The number of a release: three numbers, compared as numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    pub const fn new(first: u32, second: u32, third: u32) -> Version {
        Version(first, second, third)
    }

    pub fn read(text: &str) -> Option<Version> {
        let digits = |part: &&str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        let parts: Vec<u32> = text.split('.').map(|part| Some(part).filter(digits)?.parse().ok()).collect::<Option<_>>()?;
        let [first, second, third] = parts[..] else { return None };
        Some(Version(first, second, third))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Why a mod or a design cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrong {
    /// It was written for a later Weavr.
    Newer,
    /// It says itself that it needs this version of the app, and this one is an earlier one.
    Needs(Version),
    /// In the words of whoever reads the file, for its author.
    Broken(String),
}

impl Wrong {
    fn at(field: &str, what: &str) -> Wrong {
        Wrong::Broken(format!("{field}: {what}"))
    }
}

/// Text of a mod: the same for both languages, or one for each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words {
    en: String,
    tr: Option<String>,
}

impl Words {
    pub fn get(&self, lang: Lang) -> &str {
        match (lang, &self.tr) {
            (Lang::Tr, Some(tr)) => tr,
            _ => &self.en,
        }
    }

    /// One line of it, no longer than this and without signs that play tricks. A language in which
    /// nothing could be seen says nothing.
    pub fn trimmed(self, most: usize) -> Words {
        let trim = |text: String| -> String {
            let line = visible(&printable(&text)).split_whitespace().collect::<Vec<_>>().join(" ");
            if line.chars().all(only_joins) { String::new() } else { line.chars().take(most).collect() }
        };
        Words { en: trim(self.en), tr: self.tr.map(trim).filter(|tr| !tr.is_empty()) }
    }

    /// Itself, or these words where it says nothing.
    pub fn or(self, other: &str) -> Words {
        let en = if self.en.is_empty() { self.tr.as_deref().unwrap_or(other).to_owned() } else { self.en };
        Words { en, tr: self.tr }
    }
}

/// Signs of a text of which nothing is seen by themselves. Some scripts and emojis need them.
fn only_joins(c: char) -> bool {
    matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}')
}

/// A mark on top of the letter before it.
pub(crate) fn on_top(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}'
        | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

/// A longer text of a stranger, with its lines.
pub(crate) fn shown(text: &str) -> String {
    let text = visible(&printable(text));
    if text.chars().all(only_joins) { String::new() } else { text }
}

/// Without signs that take room or no room and show nothing, and with no more than three marks on
/// top of one letter: more of them reach into the lines around it.
fn visible(text: &str) -> String {
    let unseen = |c: char| {
        matches!(c, '\u{ad}' | '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
            | '\u{200b}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{e0000}'..='\u{e0fff}')
    };
    let mut marks = 0;
    let few = |c: &char| {
        marks = if on_top(*c) { marks + 1 } else { 0 };
        marks <= 3
    };
    text.chars().filter(|c| !unseen(*c)).filter(few).collect()
}

impl From<&str> for Words {
    fn from(text: &str) -> Words {
        Words { en: text.to_owned(), tr: None }
    }
}

impl<'de> Deserialize<'de> for Words {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Words, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged, expecting = "expected a text, or one for `en` and one for `tr`")]
        enum Either {
            One(String),
            Each { en: String, tr: Option<String> },
        }
        Ok(match Either::deserialize(from)? {
            Either::One(en) => Words { en, tr: None },
            Either::Each { en, tr } => Words { en, tr },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
    /// A window over the terminals, opened by a command.
    Window,
}

impl Side {
    /// Its size is a width.
    pub fn is_beside(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }

    pub fn usual(self) -> u16 {
        match self {
            Side::Left | Side::Right => 320,
            Side::Top | Side::Bottom => 160,
            Side::Window => 640,
        }
    }

    pub fn within(self, size: u32) -> u16 {
        let (least, most) = match self {
            Side::Left | Side::Right => (160, 900),
            Side::Top | Side::Bottom => (48, 700),
            Side::Window => (280, 1200),
        };
        size.clamp(least, most) as u16
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panel {
    pub side: Side,
    pub size: u16,
}

/// A panel along the window that is not as high as this is a line.
const HIGHER_THAN_A_LINE: u16 = 80;

impl Panel {
    /// Buttons at its end would take from what it says, and make it higher than its words.
    pub fn is_a_line(self) -> bool {
        matches!(self.side, Side::Top | Side::Bottom) && self.size < HIGHER_THAN_A_LINE
    }
}

/// What a mod may do beyond drawing and keeping its own data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Permissions {
    pub terminals: bool,
    pub folders: bool,
    pub notify: bool,
    pub send: bool,
    /// Starting agents. It is not written with the others: an earlier app reads none of what was
    /// decided about any mod when it meets a permission that it does not know (`mods-3`, D-7).
    #[serde(skip_serializing)]
    pub act: bool,
    /// Knowing the logins of its owner, in `gh` and in Weavr, and using `gh` with each of them. Not
    /// written with the others either (`mods-4`, D-3).
    #[serde(skip_serializing)]
    pub logins: bool,
    pub net: BTreeSet<String>,
    pub run: BTreeSet<String>,
}

/// How much care a permission needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Care {
    Usual,
    Careful,
    Strong,
}

impl Permissions {
    pub fn is_empty(&self) -> bool {
        *self == Permissions::default()
    }

    /// What this and `other` have both.
    pub fn within(&self, other: &Permissions) -> Permissions {
        self.beyond(&self.beyond(other))
    }

    /// What this asks for and `agreed` does not have.
    pub fn beyond(&self, agreed: &Permissions) -> Permissions {
        Permissions {
            terminals: self.terminals && !agreed.terminals,
            folders: self.folders && !agreed.folders,
            notify: self.notify && !agreed.notify,
            send: self.send && !agreed.send,
            act: self.act && !agreed.act,
            logins: self.logins && !agreed.logins,
            net: self.net.difference(&agreed.net).cloned().collect(),
            run: self.run.difference(&agreed.run).cloned().collect(),
        }
    }

    /// What matters most of it, in a word or two for a card: the text, whether it needs care, and
    /// what it names (`mods-6`, P-6). Never empty.
    pub fn in_short(&self) -> Vec<(&'static str, bool, String)> {
        let names = |set: &BTreeSet<String>| set.iter().cloned().collect::<Vec<_>>().join(", ");
        let all = [
            (!self.run.is_empty(), "mods.does_run", true, names(&self.run)),
            (self.logins, "mods.does_logins", true, String::new()),
            (self.act, "mods.does_act", true, String::new()),
            (!self.net.is_empty(), "mods.does_net", false, names(&self.net)),
            (self.send, "mods.does_send", false, String::new()),
        ];
        let does: Vec<_> = all.into_iter().filter(|(on, ..)| *on).map(|(_, text, care, names)| (text, care, names)).collect();
        if does.is_empty() { vec![("mods.does_look", false, String::new())] } else { does }
    }

    /// Whether each name in it is one, and not a sentence or an address nearby.
    pub(crate) fn check(&self) -> Result<(), Wrong> {
        if let Some(host) = self.net.iter().find(|host| !host_is_good(host)) {
            return Err(Wrong::at(
                "permissions.net",
                &format!("`{host}` is not the plain name of a server, such as api.example.com"),
            ));
        }
        if let Some(name) = self.run.iter().find(|name| !program_is_good(name)) {
            return Err(Wrong::at("permissions.run", &format!("`{name}` is not the plain name of a program, such as git")));
        }
        Ok(())
    }

    /// For the window that asks: the text of each, its care, and what it names. The strongest
    /// comes first.
    pub fn asked(&self) -> Vec<(&'static str, Care, String)> {
        let names = |set: &BTreeSet<String>| set.iter().cloned().collect::<Vec<_>>().join(", ");
        let all = [
            (!self.run.is_empty(), "mods.may_run", Care::Strong, names(&self.run)),
            (self.logins, "mods.may_logins", Care::Strong, String::new()),
            (self.act, "mods.may_act", Care::Strong, String::new()),
            (!self.net.is_empty(), "mods.may_net", Care::Careful, names(&self.net)),
            (self.send, "mods.may_send", Care::Careful, String::new()),
            (self.terminals, "mods.may_terminals", Care::Usual, String::new()),
            (self.folders, "mods.may_folders", Care::Usual, String::new()),
            (self.notify, "mods.may_notify", Care::Usual, String::new()),
        ];
        all.into_iter().filter(|(on, ..)| *on).map(|(_, text, care, names)| (text, care, names)).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Order {
    pub id: String,
    pub title: Words,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Switch,
    Choice,
    Text,
}

/// Something the owner of a mod can set. The app draws it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub id: String,
    pub title: Words,
    pub kind: Kind,
    #[serde(default)]
    pub default: Value,
    #[serde(default)]
    pub choices: Vec<Order>,
}

impl Setting {
    fn fits(&self, value: &Value) -> bool {
        match self.kind {
            Kind::Switch => value.is_boolean(),
            Kind::Choice => self.choices.iter().any(|c| value == c.id.as_str()),
            Kind::Text => value.is_string(),
        }
    }

    pub fn value(&self, kept: Option<&Value>) -> Value {
        let nothing = match self.kind {
            Kind::Switch => Value::Bool(false),
            Kind::Choice => self.choices.first().map(|c| c.id.as_str()).into(),
            Kind::Text => "".into(),
        };
        let known = [kept, Some(&self.default)].into_iter().flatten().find(|v| self.fits(v));
        known.cloned().unwrap_or(nothing)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: Words,
    pub about: Words,
    pub version: String,
    pub author: String,
    /// A web address.
    pub home: Option<String>,
    pub main: String,
    pub panel: Option<Panel>,
    pub commands: Vec<Order>,
    pub permissions: Permissions,
    pub settings: Vec<Setting>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenPanel {
    side: Side,
    size: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    #[serde(rename = "format")]
    _format: u32,
    id: String,
    name: Words,
    #[serde(default)]
    about: Words,
    #[serde(default)]
    version: String,
    #[serde(default)]
    author: String,
    home: Option<String>,
    needs: Option<String>,
    main: Option<String>,
    panel: Option<WrittenPanel>,
    #[serde(default)]
    commands: Vec<Order>,
    #[serde(default)]
    permissions: Permissions,
    #[serde(default)]
    settings: Vec<Setting>,
}

/// Reads a file of format 1; one of a later format is told apart, whatever is in it.
pub(crate) fn read_format<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, Wrong> {
    #[derive(Deserialize)]
    struct Only {
        format: u32,
    }
    let broken = |e: serde_json::Error| Wrong::Broken(e.to_string());
    if serde_json::from_str::<Only>(text).map_err(broken)?.format > FORMAT {
        return Err(Wrong::Newer);
    }
    serde_json::from_str(text).map_err(broken)
}

/// A name for a folder that is good on every system and never leads anywhere else.
pub fn id_is_good(id: &str) -> bool {
    let signs = id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    let device = ["con", "prn", "aux", "nul"].contains(&id)
        || (id.len() == 4 && (id.starts_with("com") || id.starts_with("lpt")) && id.as_bytes()[3].is_ascii_digit());
    signs && (2..=40).contains(&id.len()) && !id.starts_with('-') && !id.ends_with('-') && !device
}

pub(crate) fn check_id(field: &str, id: &str) -> Result<(), Wrong> {
    let rule = "2 to 40 lower-case letters, digits and -, and no name Windows keeps for itself";
    if id_is_good(id) { Ok(()) } else { Err(Wrong::at(field, rule)) }
}

/// A script inside the folder of the mod, with `/` between folders.
pub fn script_is_good(path: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty() && !p.starts_with('.') && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    path.ends_with(".js") && path.len() <= 200 && path.split('/').all(part)
}

fn host_is_good(host: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && !p.starts_with('-')
            && !p.ends_with('-')
            && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let parts: Vec<&str> = host.split('.').collect();
    // The last part has a letter: a number would be an address of a computer nearby.
    let named = parts.last().is_some_and(|last| last.bytes().any(|b| b.is_ascii_lowercase()));
    parts.len() >= 2 && host.len() <= 253 && named && parts.into_iter().all(part)
}

fn program_is_good(name: &str) -> bool {
    let signs = name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    signs && !name.is_empty() && name.len() <= 60 && !name.starts_with(['.', '-'])
}

/// The version of the app a mod needs, as far as that can be read.
fn needs(text: &str) -> Option<Version> {
    Version::read(serde_json::from_str::<Value>(text).ok()?["needs"].as_str()?)
}

impl Manifest {
    /// `app`: the version of the app that reads it.
    pub fn read(text: &str, app: Version) -> Result<Manifest, Wrong> {
        // Before the rest: that may hold what only a later app understands.
        if let Some(needs) = needs(text).filter(|needs| *needs > app) {
            return Err(Wrong::Needs(needs));
        }
        let w: Written = read_format(text)?;
        if w.needs.is_some_and(|needs| Version::read(&needs).is_none()) {
            return Err(Wrong::at("needs", "the lowest version of Weavr it works with, such as 1.0.12"));
        }
        check_id("id", &w.id)?;
        let main = w.main.unwrap_or_else(|| "main.js".to_owned());
        if !script_is_good(&main) {
            return Err(Wrong::at("main", "a .js file in the folder of the mod"));
        }
        w.permissions.check()?;
        let name = w.name.trimmed(NAME);
        if name.en.is_empty() {
            return Err(Wrong::at("name", "it is empty"));
        }
        let mut seen = BTreeSet::new();
        for id in w.commands.iter().map(|c| &c.id).chain(w.settings.iter().map(|s| &s.id)) {
            check_id("commands and settings", id).or_else(|e| if id.len() == 1 { Ok(()) } else { Err(e) })?;
            if !seen.insert(id) {
                return Err(Wrong::at("commands and settings", &format!("`{id}` is there twice")));
            }
        }
        if let Some(empty) = w.settings.iter().find(|s| s.kind == Kind::Choice && s.choices.is_empty()) {
            return Err(Wrong::at("settings", &format!("`{}` has no choices", empty.id)));
        }
        let short = |text: String| Words::from(text.as_str()).trimmed(NAME).en;
        let titled = |order: Order| Order { title: order.title.trimmed(NAME), ..order };
        let settings = w.settings.into_iter().map(|s| Setting {
            title: s.title.trimmed(NAME * 2),
            choices: s.choices.into_iter().map(titled).collect(),
            ..s
        });
        Ok(Manifest {
            name,
            about: w.about.trimmed(ABOUT),
            version: short(w.version),
            author: short(w.author),
            home: w.home.filter(|home| web_address(home).is_some()),
            main,
            panel: w.panel.map(|p| Panel { side: p.side, size: p.size.map_or(p.side.usual(), |size| p.side.within(size)) }),
            commands: w.commands.into_iter().map(titled).collect(),
            permissions: w.permissions,
            settings: settings.collect(),
            id: w.id,
        })
    }

    /// The value of every setting: what is kept where it still fits, else the default.
    pub fn values(&self, kept: &Map<String, Value>) -> Map<String, Value> {
        self.settings.iter().map(|s| (s.id.clone(), s.value(kept.get(&s.id)))).collect()
    }
}

/// The server of an address that begins with `https://`, in lower case. Anything that could be
/// read in two ways is no address: a name before `@`, another port, spaces and backslashes.
pub fn web_address(address: &str) -> Option<String> {
    if address.len() > 4000 || address.bytes().any(|b| b <= b' ' || b == 0x7F || matches!(b, b'\\' | b'"' | b'\'' | b'<' | b'>'))
    {
        return None;
    }
    let rest = address.strip_prefix("https://")?;
    let server = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let server = server.strip_suffix(":443").unwrap_or(&server);
    host_is_good(server).then(|| server.to_owned())
}

/// Where a mod or a design is brought in from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A folder on this computer, as it was typed.
    Folder(String),
    GitHub {
        owner: String,
        repository: String,
        /// Inside the repository; empty for all of it.
        folder: String,
        /// A branch, a tag or a commit; `None`: what the repository shows first.
        at: Option<String>,
    },
}

impl Source {
    /// `C:\\mods\\board`, `owner/repository/folder@v1`, or the address of a folder on GitHub.
    pub fn read(typed: &str) -> Option<Source> {
        let typed = typed.trim().trim_matches('"');
        let drive = typed.as_bytes().get(1) == Some(&b':');
        if drive || typed.starts_with(['/', '\\']) {
            return Some(Source::Folder(typed.to_owned()));
        }
        let web = typed.strip_prefix("https://").unwrap_or(typed);
        let on_github = web.strip_prefix("github.com/").or_else(|| web.strip_prefix("www.github.com/"));
        if on_github.is_none() && web != typed {
            return None;
        }
        let (path, mut at) = match on_github.unwrap_or(typed).trim_end_matches('/').rsplit_once('@') {
            Some((path, at)) => (path, Some(at.to_owned())),
            None => (on_github.unwrap_or(typed).trim_end_matches('/'), None),
        };
        let mut parts: Vec<&str> = path.split('/').collect();
        if on_github.is_some() && parts.get(2) == Some(&"tree") {
            at = Some((*parts.get(3)?).to_owned());
            parts.drain(2..4);
        }
        let plain = |p: &str| {
            let signs = p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
            signs && !p.is_empty() && !p.starts_with(['.', '-']) && p.len() <= 100
        };
        if parts.len() < 2 || !parts.iter().all(|p| plain(p)) || !at.iter().all(|at| plain(at)) {
            return None;
        }
        let repository = parts[1].strip_suffix(".git").unwrap_or(parts[1]).to_owned();
        Some(Source::GitHub { owner: parts[0].to_owned(), repository, folder: parts[2..].join("/"), at })
    }

    /// The account on GitHub.
    pub fn owner(&self) -> Option<&str> {
        match self {
            Source::GitHub { owner, .. } => Some(owner),
            Source::Folder(_) => None,
        }
    }

    /// The same folder of the same repository, at whatever commit. GitHub does not tell capital
    /// letters in names apart.
    pub fn is_same_place(&self, other: &Source) -> bool {
        match (self, other) {
            (
                Source::GitHub { owner, repository, folder, .. },
                Source::GitHub { owner: other_owner, repository: other_repository, folder: other_folder, .. },
            ) => {
                owner.eq_ignore_ascii_case(other_owner)
                    && repository.eq_ignore_ascii_case(other_repository)
                    && folder == other_folder
            }
            _ => self == other,
        }
    }

    /// As it is kept, but with only the beginning of a commit: for people.
    pub fn short(&self) -> String {
        let cut = |at: &String| if at.len() == 40 { at.chars().take(7).collect() } else { at.clone() };
        match self {
            Source::GitHub { owner, repository, folder, at } => {
                let (owner, repository, folder) = (owner.clone(), repository.clone(), folder.clone());
                Source::GitHub { owner, repository, folder, at: at.as_ref().map(cut) }.words()
            }
            Source::Folder(_) => self.words(),
        }
    }

    /// Where it is, without the commit.
    pub fn place(&self) -> String {
        let words = self.words();
        match self {
            Source::GitHub { at: Some(at), .. } => words.strip_suffix(&format!("@{at}")).unwrap_or(&words).to_owned(),
            _ => words,
        }
    }

    /// As it is typed and kept.
    pub fn words(&self) -> String {
        match self {
            Source::Folder(folder) => folder.clone(),
            Source::GitHub { owner, repository, folder, at } => {
                let folder = if folder.is_empty() { String::new() } else { format!("/{folder}") };
                format!("{owner}/{repository}{folder}{}", at.as_ref().map(|at| format!("@{at}")).unwrap_or_default())
            }
        }
    }
}

/// Whether a mod may ask for this address: over HTTPS, and only from a server it named.
pub fn allowed_address(address: &str, net: &BTreeSet<String>) -> bool {
    web_address(address).is_some_and(|server| net.contains(&server))
}

/// A space for what stood between words, nothing for the other signs that nobody sees.
fn spaced(text: &str) -> String {
    let spaced: String = text.chars().map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).collect();
    printable(&spaced)
}

/// What a new agent begins with, as one line. It is as long as it was written.
pub fn plain_task(text: &str) -> String {
    spaced(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

const MARKS: (&str, &str) = ("<wr>", "</wr>");

/// What goes to an agent that its owner did not type there: always between Weavr's own marks. So it
/// never begins with a sign that the agent takes for a command to itself, as `!` or `/` is, and
/// it cannot end the marks before its end. Every `@` is set apart from the word after it: an agent
/// attaches the file that `@name` means without asking.
pub fn as_words(text: &str) -> String {
    let is_mark = |after: &str| {
        let name = after.trim_start_matches(|c: char| c == '/' || c.is_whitespace());
        let is_ours = name.get(..2).is_some_and(|two| two.eq_ignore_ascii_case("wr"));
        is_ours && !name[2..].starts_with(|c: char| c.is_alphanumeric())
    };
    let mut out = String::from(MARKS.0);
    let mut rest = text.chars();
    while let Some(c) = rest.next() {
        let after = rest.as_str();
        out.push(if c == '<' && is_mark(after) { '(' } else { c });
        // The end of the text is followed by a mark, which is no name.
        if c == '@' && after.starts_with(|next: char| !next.is_whitespace()) {
            out.push(' ');
        }
    }
    out + MARKS.1
}

/// A prompt as a person reads it, without the marks of [`as_words`]. Its end may be cut off.
pub fn without_marks(prompt: &str) -> &str {
    let inside = prompt.strip_prefix(MARKS.0);
    inside.map_or(prompt, |inside| inside.strip_suffix(MARKS.1).unwrap_or(inside))
}

/// A line as it is typed for an agent: one line, and nothing in it that a terminal takes for a key.
pub fn plain_line(text: &str) -> String {
    let mut line = String::new();
    for word in spaced(text).split_whitespace() {
        if line.len() + word.len() + 1 > LINE {
            let room = LINE.saturating_sub(line.len() + usize::from(!line.is_empty()));
            let cut: String = word.char_indices().take_while(|(at, c)| at + c.len_utf8() <= room).map(|(_, c)| c).collect();
            if !cut.is_empty() {
                line.extend((!line.is_empty()).then_some(' '));
                line.push_str(&cut);
            }
            break;
        }
        line.extend((!line.is_empty()).then_some(' '));
        line.push_str(word);
    }
    line
}
