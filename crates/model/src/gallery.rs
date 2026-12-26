//! The public list of mods and designs (`mods-1` 4.6). Others write what is in it, so all of it
//! is read as text to show, and a place to bring something in from.
use serde::Deserialize;

use crate::mods::{Permissions, Source, Words, Wrong, read_format};

pub const ADDRESS: &str = "https://weavr.dev/gallery.json";
/// So many are shown.
const MOST: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub is_design: bool,
    pub name: Words,
    pub about: Words,
    pub author: String,
    pub from: Source,
    pub permissions: Permissions,
}

#[derive(Deserialize)]
struct Written {
    #[serde(rename = "format")]
    _format: u32,
    #[serde(default)]
    entries: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct WrittenEntry {
    kind: String,
    name: Words,
    #[serde(default)]
    about: Words,
    #[serde(default)]
    author: String,
    from: String,
    #[serde(default)]
    permissions: Permissions,
}

/// One entry that cannot be read is left out: it must not take the others with it.
pub fn read(text: &str) -> Result<Vec<Entry>, Wrong> {
    let list: Written = read_format(text)?;
    let one = |value: serde_json::Value| {
        let w: WrittenEntry = serde_json::from_value(value).ok()?;
        let is_design = match w.kind.as_str() {
            "mod" => false,
            "design" => true,
            _ => return None,
        };
        // Only from GitHub: a folder of this computer in a public list would be a trick.
        let from = Source::read(&w.from).filter(|from| matches!(from, Source::GitHub { .. }))?;
        let author = Words::from(w.author.as_str()).trimmed(60).get(crate::text::Lang::En).to_owned();
        let (name, about) = (w.name.trimmed(60), w.about.trimmed(400));
        Some(Entry { is_design, name, about, author, from, permissions: w.permissions })
    };
    Ok(list.entries.into_iter().filter_map(one).take(MOST).collect())
}
