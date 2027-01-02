//! The public list of mods and designs (`mods-2`). Strangers write what is in it, so all of it is
//! read as text to show, and a place to bring something in from.
use std::collections::HashSet;

use serde::Deserialize;
use serde_json::Value;

use crate::design::colours_of;
use crate::mods::{Permissions, Side, Source, Words, Wrong, id_is_good, read_format};
use crate::search;
use crate::text::Lang;
use crate::theme::Theme;

pub const ADDRESS: &str = "https://weavr.dev/gallery.json";
/// So many are shown.
const MOST: usize = 500;
/// Noted for a copy that came with the app, when mods still did (until 1.0.7).
const WITH_THE_APP: &str = "weavr";

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub is_design: bool,
    pub id: Option<String>,
    pub name: Words,
    pub about: Words,
    /// Always a place on GitHub.
    pub from: Source,
    pub permissions: Permissions,
    /// Where the panel of a mod will stand.
    pub panel: Option<Side>,
    /// A theme in the dark and in the light, as far as the list says its colours.
    pub colours: Option<(Theme, Theme)>,
    /// Empty if it says none that looks like one. So is the licence.
    pub version: String,
    pub license: String,
    pub stars: Option<u64>,
    /// Year, month and day.
    updated: Option<[String; 3]>,
    /// Somebody of Weavr read this very commit.
    pub checked: bool,
}

/// What somebody looks for (`mods-6`, P-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Panels,
    Agents,
    GitHub,
    Themes,
}

impl Sort {
    pub const ALL: [(Sort, &'static str); 4] = [
        (Sort::Panels, "mods.sort_panels"),
        (Sort::Agents, "mods.sort_agents"),
        (Sort::GitHub, "mods.sort_github"),
        (Sort::Themes, "mods.themes"),
    ];

    /// Whether a mod with this is of it.
    pub fn has(self, panel: bool, may: &Permissions) -> bool {
        match self {
            Sort::Panels => panel,
            Sort::Agents => may.send || may.act,
            Sort::GitHub => may.logins || may.run.contains("gh"),
            Sort::Themes => false,
        }
    }
}

/// What an entry cannot do without. The rest is taken as far as it can be read.
#[derive(Deserialize)]
struct Needed {
    kind: String,
    from: String,
    #[serde(default)]
    permissions: Permissions,
}

#[derive(Deserialize)]
struct Written {
    #[serde(rename = "format")]
    _format: u32,
    #[serde(default)]
    entries: Vec<Value>,
}

/// One entry that cannot be read is left out: it must not take the others with it.
pub fn read(text: &str) -> Result<Vec<Entry>, Wrong> {
    let list: Written = read_format(text)?;
    let mut seen = HashSet::new();
    let entries = list.entries.iter().filter_map(one).filter(|one| seen.insert((one.is_design, one.from.words())));
    Ok(entries.take(MOST).collect())
}

fn one(value: &Value) -> Option<Entry> {
    let needed = Needed::deserialize(value).ok()?;
    let is_design = match needed.kind.as_str() {
        "mod" => false,
        "design" => true,
        _ => return None,
    };
    needed.permissions.check().ok()?;
    // Only from GitHub: a folder of this computer in a public list would be a trick.
    let from = Source::read(&needed.from).filter(|from| matches!(from, Source::GitHub { .. }))?;
    let Source::GitHub { repository, folder, at, .. } = &from else { return None };
    let last = folder.rsplit('/').next().filter(|last| !last.is_empty());
    let text = |field: &str| value[field].as_str().unwrap_or_default();
    let words = |field: &str| Words::deserialize(&value[field]).unwrap_or_default();
    // The list as it was says no id, and its folders have the name of it.
    let id = value["id"].as_str().or(last).filter(|id| id_is_good(id)).map(str::to_owned);
    Some(Entry {
        is_design,
        id,
        name: words("name").trimmed(60).or(last.unwrap_or(repository)),
        about: words("about").trimmed(400),
        panel: Side::deserialize(&value["panel"]).ok().filter(|_| !is_design),
        colours: is_design.then(|| colours_of(&value["design"]["colours"])),
        permissions: needed.permissions,
        version: version(text("version")).to_owned(),
        license: license(text("license")).to_owned(),
        stars: value["stars"].as_u64(),
        updated: day(text("updated")),
        checked: value["checked"] == true && at.as_deref().is_some_and(is_commit),
        from,
    })
}

fn is_commit(at: &str) -> bool {
    at.len() == 40 && at.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What somebody wrote as a version, if it looks like one, else nothing.
pub fn version(written: &str) -> &str {
    let number = written.strip_prefix('v').unwrap_or(written);
    let signs = written.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'_'));
    if signs && written.len() <= 30 && number.starts_with(|c: char| c.is_ascii_digit()) { written } else { "" }
}

/// As SPDX writes them, such as `MIT OR Apache-2.0`.
fn license(written: &str) -> &str {
    let signs = written.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'(' | b')' | b' '));
    if signs && written.len() <= 60 && written != "NOASSERTION" { written } else { "" }
}

fn day(written: &str) -> Option<[String; 3]> {
    let parts: Vec<&str> = written.split('-').collect();
    let [year, month, day] = parts[..] else { return None };
    let number = |text: &str, long: usize| {
        text.parse::<u32>().ok().filter(|_| text.len() == long && text.bytes().all(|b| b.is_ascii_digit()))
    };
    number(year, 4)?;
    let good = (1..=12).contains(&number(month, 2)?) && (1..=31).contains(&number(day, 2)?);
    good.then(|| [year, month, day].map(str::to_owned))
}

impl Entry {
    /// Whose it is. What somebody wrote as the author is never shown: that can be any name.
    pub fn owner(&self) -> &str {
        self.from.owner().unwrap_or_default()
    }

    /// Its account and repository, if it is all of that at one commit.
    pub(crate) fn whole_repository(&self) -> Option<(&str, &str)> {
        match &self.from {
            Source::GitHub { owner, repository, folder, at: Some(at) } if folder.is_empty() && is_commit(at) => {
                Some((owner, repository))
            }
            _ => None,
        }
    }

    pub fn is_sort(&self, sort: Sort) -> bool {
        if self.is_design { sort == Sort::Themes } else { sort.has(self.panel.is_some(), &self.permissions) }
    }

    /// To stand in an order by it; the newest is the greatest.
    pub fn updated(&self) -> Option<&[String; 3]> {
        self.updated.as_ref()
    }

    pub fn day(&self, lang: Lang) -> Option<String> {
        let [year, month, day] = self.updated.as_ref()?;
        Some(if lang == Lang::Tr { format!("{day}.{month}.{year}") } else { format!("{year}-{month}-{day}") })
    }

    /// Where its files can be read in a browser: those that would be installed.
    pub fn address(&self) -> String {
        let Source::GitHub { owner, repository, folder, at } = &self.from else { return String::new() };
        let all = format!("https://github.com/{owner}/{repository}");
        if at.is_none() && folder.is_empty() {
            return all;
        }
        let address = format!("{all}/tree/{}/{folder}", at.as_deref().unwrap_or("HEAD"));
        address.trim_end_matches('/').to_owned()
    }

    /// Whether a copy that came from there is one of this (U-1).
    pub fn is_of(&self, copy: &Source) -> bool {
        moved(&self.from, self.is_design).unwrap_or_else(|| self.from.clone()).is_same_place(copy)
    }

    /// Whether this is another commit than the one that the copy came from (U-2).
    pub fn is_newer_than(&self, copy: &Source) -> bool {
        let at = |source: &Source| match source {
            Source::GitHub { at, .. } => at.clone(),
            Source::Folder(_) => None,
        };
        let listed = at(&self.from).filter(|at| is_commit(at));
        listed.is_some() && listed != at(copy)
    }

    /// Whether every word that was typed is in it somewhere (B-4).
    pub fn fits(&self, typed: &str, lang: Lang) -> bool {
        let names = [self.name.get(lang), self.name.get(Lang::En), self.about.get(lang)];
        let all = [&names[..], &[self.owner(), self.id.as_deref().unwrap_or_default()]].concat();
        search::score(typed, &all.join(" "), "").is_some()
    }
}

/// Where a copy came from that is noted as `from`. Those that came with the app or from its
/// repository belong to repositories of their own now (U-6).
pub fn origin(from: &str, id: &str, is_design: bool) -> Option<Source> {
    if from == WITH_THE_APP {
        return Some(ours(id, is_design));
    }
    let source = Source::read(from)?;
    Some(moved(&source, is_design).unwrap_or(source))
}

/// The repository that took the place of a folder in the one of the app.
fn moved(source: &Source, is_design: bool) -> Option<Source> {
    let Source::GitHub { owner, repository, folder, .. } = source else { return None };
    let was_ours = owner.eq_ignore_ascii_case("weavr-dev") && repository.eq_ignore_ascii_case("weavr-app");
    let id = folder.strip_prefix(if is_design { "gallery/designs/" } else { "gallery/mods/" })?;
    (was_ours && id_is_good(id)).then(|| ours(id, is_design))
}

fn ours(id: &str, is_design: bool) -> Source {
    let repository = format!("{}-{id}", if is_design { "theme" } else { "mod" });
    Source::GitHub { owner: "weavr-dev".to_owned(), repository, folder: String::new(), at: None }
}
