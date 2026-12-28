//! The folders of mods and designs, and what the app remembers about them.
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use weavr_app_model::design::Design;
use weavr_app_model::gallery;
use weavr_app_model::mods::{Manifest, Permissions, Side, Source, Wrong, id_is_good, script_is_good};
use weavr_app_model::unseen::Deeds;
use weavr_app_mods::Script;

use crate::program::version;
use crate::ui::unsent::write_whole;

/// What a mod may keep, in bytes.
const MOST_KEPT: usize = 1 << 20;
const MOST_FILES: usize = 500;
const DEEPEST: usize = 8;
const LARGEST_SCRIPTS: u64 = 4 << 20;
/// For an author who named the folder in another way.
const NAME: &str = "the name of the folder has to be the id: 2 to 40 lower-case letters, digits and -";

/// The service takes no more names at once, and no longer name of an account on GitHub.
const MOST_COUNTED: usize = 50;
const LONGEST_OWNER: usize = 39;

/// What a person decided about a mod.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub on: bool,
    pub agreed: Permissions,
    /// Where it was brought in from.
    pub from: String,
    /// What `print` said of it then.
    pub print: Option<String>,
    /// Lines for agents go without being shown first.
    pub unasked: bool,
    /// The same for agents that it starts.
    pub starts_unasked: bool,
    /// Its panel was closed.
    #[serde(deserialize_with = "or_usual")]
    pub hidden: bool,
    /// At the left or right two letters stand for it.
    #[serde(deserialize_with = "or_usual")]
    pub small: bool,
    /// Whether its panel has the buttons of the app. `None`: unless it is a line.
    #[serde(deserialize_with = "or_usual")]
    pub buttons: Option<bool>,
    #[serde(deserialize_with = "or_usual")]
    pub side: Option<Side>,
    #[serde(deserialize_with = "or_usual")]
    pub size: Option<u16>,
    pub settings: Map<String, Value>,
    /// Whether the public gallery had it when that was last seen here. `None`: nobody looked.
    pub listed: Option<bool>,
}

/// A place that is broken, or that only a later app knows, is the usual one. The other choices stay.
fn or_usual<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(from: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(from)?).unwrap_or_default())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Decided {
    pub mods: BTreeMap<String, Kept>,
    /// The chosen design; `None`: the one everybody starts with.
    pub design: Option<String>,
    /// Where each design was brought in from. Up to version 1.0.7 this was not noted.
    pub designs: BTreeMap<String, Came>,
    /// Every mod asks before it acts, whatever was allowed for it.
    pub always_ask: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Came {
    pub from: String,
    pub print: Option<String>,
}

/// The designs that came with the app as long as it brought some.
const WITH_THE_APP: [&str; 3] = ["harbour", "paper", "control-room"];

impl Decided {
    /// Where the copy that is here came from, as far as that is known, and what it was like then.
    pub fn came(&self, id: &str, is_design: bool) -> (Option<Source>, Option<&str>) {
        let (from, print) = match (self.mods.get(id), self.designs.get(id)) {
            (Some(kept), _) if !is_design => (kept.from.as_str(), kept.print.as_deref()),
            (_, Some(came)) if is_design => (came.from.as_str(), came.print.as_deref()),
            _ if is_design && WITH_THE_APP.contains(&id) => ("weavr", None),
            _ => return (None, None),
        };
        (gallery::origin(from, id, is_design), print)
    }

    /// The mods of the gallery that are on, as the daily count names them (`count-1` M-4).
    /// `is_there`: whether the folder of the mod with this id is there and was read.
    pub fn counted(&self, is_there: impl Fn(&str) -> bool) -> Vec<String> {
        let on = self.mods.iter().filter(|(id, kept)| kept.on && is_there(id));
        let name = |(id, kept): (&String, &Kept)| {
            let Some(Source::GitHub { owner, repository, .. }) = self.came(id, false).0 else { return None };
            let (owner, repository) = (owner.to_ascii_lowercase(), repository.to_ascii_lowercase());
            let listed = kept.listed.unwrap_or(owner == "weavr-dev" && repository.starts_with("mod-"));
            (listed && owner.len() <= LONGEST_OWNER).then(|| format!("{owner}/{repository}"))
        };
        on.filter_map(name).collect::<BTreeSet<_>>().into_iter().take(MOST_COUNTED).collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found<T> {
    pub id: String,
    pub folder: PathBuf,
    pub what: Result<T, Wrong>,
    /// Another one when a file in the folder changed, as far as name, length and time tell. `None`:
    /// what is there now counts as another one in any case.
    pub stamp: Option<u64>,
}

pub trait Kind: Sized {
    const FOLDER: &'static str;
    const FILE: &'static str;
    fn read(text: &str) -> Result<Self, Wrong>;
    fn id(&self) -> &str;
}

impl Kind for Manifest {
    const FOLDER: &'static str = "mods";
    const FILE: &'static str = "mod.json";
    fn read(text: &str) -> Result<Self, Wrong> {
        Manifest::read(text, version())
    }
    fn id(&self) -> &str {
        &self.id
    }
}

impl Kind for Design {
    const FOLDER: &'static str = "designs";
    const FILE: &'static str = "design.json";
    fn read(text: &str) -> Result<Self, Wrong> {
        Design::read(text)
    }
    fn id(&self) -> &str {
        &self.id
    }
}

/// Everything below Weavr's own folder that belongs to mods and designs.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

/// The files below `folder` with their paths from there, written with `/`. Links are left out.
pub fn files_in(folder: &Path) -> Vec<(String, PathBuf, std::fs::Metadata)> {
    let mut found = Vec::new();
    let mut folders = vec![(folder.to_path_buf(), String::new(), 0)];
    while let Some((folder, before, depth)) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(data) = entry.path().symlink_metadata() else { continue };
            // Nothing hidden: the history of a repository is not a part of the mod.
            if name.starts_with('.') || data.is_symlink() {
                continue;
            }
            let path = format!("{before}{name}");
            if data.is_dir() && depth < DEEPEST {
                folders.push((entry.path(), format!("{path}/"), depth + 1));
            } else if data.is_file() {
                found.push((path, entry.path(), data));
            }
            if found.len() > MOST_FILES {
                return found;
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn stamp(folder: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    for (path, _, data) in files_in(folder) {
        (path, data.len(), data.modified().ok()).hash(&mut hasher);
    }
    hasher.finish()
}

/// A short text for what is in the files of a folder: another one when somebody changed them. It
/// protects from nothing; it is there to ask before work is lost.
pub fn print(folder: &Path) -> Option<String> {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut add = |bytes: &[u8]| {
        for byte in (bytes.len() as u64).to_le_bytes().iter().chain(bytes) {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for (name, path, _) in files_in(folder) {
        add(name.as_bytes());
        add(&std::fs::read(path).ok()?);
    }
    Some(format!("{hash:016x}"))
}

/// The text of a file, without the mark some editors put before it.
pub fn text_of(file: &Path) -> std::io::Result<String> {
    let text = std::fs::read_to_string(file)?;
    Ok(text.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(text))
}

pub fn read_in<T: Kind>(folder: &Path) -> Result<T, Wrong> {
    let text = text_of(&folder.join(T::FILE)).map_err(|e| Wrong::Broken(format!("{}: {e}", T::FILE)))?;
    T::read(&text)
}

impl Store {
    pub fn new(root: &Path) -> Store {
        Store { root: root.to_owned() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn folder<T: Kind>(&self) -> PathBuf {
        self.root.join(T::FOLDER)
    }

    fn decided_file(&self) -> PathBuf {
        self.root.join("mods.json")
    }

    pub(super) fn data_file(&self, id: &str) -> PathBuf {
        self.root.join("mods-data").join(format!("{id}.json"))
    }

    fn deeds_file(&self) -> PathBuf {
        self.root.join("mods-did.json")
    }

    /// What mods did without asking, and on being asked (`mods-3` 3.5).
    pub fn deeds(&self, now_ms: i64) -> Deeds {
        match std::fs::read_to_string(self.deeds_file()) {
            Ok(text) => Deeds::read(&text, now_ms),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Deeds::default(),
            Err(_) => Deeds::untold(now_ms),
        }
    }

    pub fn note(&self, deeds: &Deeds) -> std::io::Result<()> {
        write_whole(&self.deeds_file(), &serde_json::to_string(deeds)?)
    }

    pub fn decided(&self) -> Decided {
        let text = std::fs::read_to_string(self.decided_file()).ok();
        let written: Value = text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        let mut decided = Decided::deserialize(&written).unwrap_or_default();
        for (id, kept) in &mut decided.mods {
            let is_agreed = |name: &str| written["mods"][id][name] == true;
            (kept.agreed.act, kept.agreed.logins) = (is_agreed("act"), is_agreed("logins"));
        }
        decided
    }

    pub fn decide(&self, decided: &Decided) -> std::io::Result<()> {
        let mut written = serde_json::to_value(decided)?;
        // Beside what was agreed to and not in it: an earlier app reads past this, and asks again.
        for (id, kept) in &decided.mods {
            for (name, _) in [("act", kept.agreed.act), ("logins", kept.agreed.logins)].iter().filter(|(_, agreed)| *agreed) {
                written["mods"][id][name] = true.into();
            }
        }
        write_whole(&self.decided_file(), &serde_json::to_string_pretty(&written)?)
    }

    /// Every folder of that kind, in the order of their ids. One whose name cannot be an id is among
    /// them if somebody means it: it holds a manifest.
    pub fn found<T: Kind>(&self) -> Vec<Found<T>> {
        let mut all: Vec<Found<T>> = std::fs::read_dir(self.folder::<T>())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let (id, folder) = (entry.file_name().to_string_lossy().into_owned(), entry.path());
                let meant = id_is_good(&id) || !id.starts_with('.') && folder.join(T::FILE).is_file();
                (meant && folder.is_dir()).then(|| self.look::<T>(id, folder))
            })
            .collect();
        all.sort_by(|a, b| a.id.cmp(&b.id));
        all
    }

    fn look<T: Kind>(&self, id: String, folder: PathBuf) -> Found<T> {
        // Before it is read: what changes meanwhile is seen the next time.
        let stamp = stamp(&folder);
        let what = read_in::<T>(&folder).and_then(|what| {
            let same = what.id() == id;
            if same {
                Ok(what)
            } else {
                Err(Wrong::Broken(format!("id: the folder is called `{id}`, and the id is another one")))
            }
        });
        let what = if id_is_good(&id) { what } else { Err(Wrong::Broken(NAME.to_owned())) };
        Found { id, folder, what, stamp: Some(stamp) }
    }

    /// The scripts of a mod.
    pub fn scripts(folder: &Path, main: &str) -> std::io::Result<Script> {
        let mut size = 0;
        let mut files = BTreeMap::new();
        for (name, path, data) in files_in(folder) {
            if script_is_good(&name) {
                size += data.len();
                if size > LARGEST_SCRIPTS {
                    return Err(std::io::Error::other("the scripts are larger than 4 MB"));
                }
                files.insert(name, text_of(&path)?);
            }
        }
        if !files.contains_key(main) {
            return Err(std::io::Error::other(format!("{main} is missing")));
        }
        Ok(Script { main: main.to_owned(), files })
    }

    /// What a mod kept.
    pub fn data(&self, id: &str) -> Map<String, Value> {
        std::fs::read_to_string(self.data_file(id)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    pub fn keep(&self, id: &str, data: &Map<String, Value>) -> Result<(), String> {
        let text = serde_json::to_string(data).map_err(|e| e.to_string())?;
        if text.len() > MOST_KEPT {
            return Err("a mod keeps no more than 1 MB".to_owned());
        }
        write_whole(&self.data_file(id), &text).map_err(|e| e.to_string())
    }

    /// Whether it is the name of something in the folder of that kind, and no way out of it.
    fn holds<T: Kind>(&self, name: &str) -> bool {
        std::fs::read_dir(self.folder::<T>()).into_iter().flatten().flatten().any(|entry| entry.file_name() == name)
    }

    /// Takes away the folder; for a mod also what it kept.
    pub fn remove<T: Kind>(&self, id: &str) -> std::io::Result<()> {
        if !id_is_good(id) && !self.holds::<T>(id) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let folder = self.folder::<T>().join(id);
        // An author may have put a link here: that goes, and not what it leads to.
        match folder.symlink_metadata() {
            Ok(_) => std::fs::remove_dir_all(&folder)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        if T::FOLDER == Manifest::FOLDER {
            let _ = std::fs::remove_file(self.data_file(id));
        }
        Ok(())
    }
}
