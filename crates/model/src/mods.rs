//! What a mod says about itself: its manifest, the permissions it asks for, and the checks of
//! what it wants to reach (`mods-1`). Nothing here runs anything.
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::text::{Lang, printable};

/// The version of what mods can say and do.
pub const FORMAT: u32 = 1;
/// The longest line for an agent, in bytes.
const LINE: usize = 4000;
const NAME: usize = 60;
const ABOUT: usize = 400;

/// Why a mod or a design cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrong {
    /// It was written for a later Weavr.
    Newer,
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

    /// One line of it, no longer than this and without signs that play tricks.
    pub fn trimmed(self, most: usize) -> Words {
        let trim = |text: String| -> String {
            printable(&text).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect()
        };
        Words { en: trim(self.en), tr: self.tr.map(trim) }
    }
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

/// What a mod may do beyond drawing and keeping its own data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Permissions {
    pub terminals: bool,
    pub folders: bool,
    pub notify: bool,
    pub send: bool,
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

    /// What this asks for and `agreed` does not have.
    pub fn beyond(&self, agreed: &Permissions) -> Permissions {
        Permissions {
            terminals: self.terminals && !agreed.terminals,
            folders: self.folders && !agreed.folders,
            notify: self.notify && !agreed.notify,
            send: self.send && !agreed.send,
            net: self.net.difference(&agreed.net).cloned().collect(),
            run: self.run.difference(&agreed.run).cloned().collect(),
        }
    }

    /// For the window that asks: the text of each, its care, and what it names. The strongest
    /// comes first.
    pub fn asked(&self) -> Vec<(&'static str, Care, String)> {
        let names = |set: &BTreeSet<String>| set.iter().cloned().collect::<Vec<_>>().join(", ");
        let all = [
            (!self.run.is_empty(), "mods.may_run", Care::Strong, names(&self.run)),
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

impl Manifest {
    pub fn read(text: &str) -> Result<Manifest, Wrong> {
        let w: Written = read_format(text)?;
        check_id("id", &w.id)?;
        let main = w.main.unwrap_or_else(|| "main.js".to_owned());
        if !script_is_good(&main) {
            return Err(Wrong::at("main", "a .js file in the folder of the mod"));
        }
        if let Some(host) = w.permissions.net.iter().find(|host| !host_is_good(host)) {
            return Err(Wrong::at(
                "permissions.net",
                &format!("`{host}` is not the plain name of a server, such as api.example.com"),
            ));
        }
        if let Some(name) = w.permissions.run.iter().find(|name| !program_is_good(name)) {
            return Err(Wrong::at("permissions.run", &format!("`{name}` is not the plain name of a program, such as git")));
        }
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

    /// As it is shown and kept.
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

/// A line as it is typed for an agent: one line, and nothing in it that a terminal takes for a key.
pub fn plain_line(text: &str) -> String {
    // A space for what stood between words, nothing for the rest.
    let spaced: String = text.chars().map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).collect();
    let mut line = String::new();
    for word in printable(&spaced).split_whitespace() {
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
