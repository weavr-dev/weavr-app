//! What people read, in English and Turkish. The texts are in `locales/`.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::mac::MAC;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    Tr,
}

impl Lang {
    /// From a language name such as `tr-TR`; English for all the app does not speak.
    pub fn from_system(name: &str) -> Lang {
        if name.to_ascii_lowercase().starts_with("tr") { Lang::Tr } else { Lang::En }
    }
}

pub struct Texts {
    pub lang: Lang,
    mac: bool,
    texts: BTreeMap<String, String>,
}

impl Texts {
    pub fn new(lang: Lang) -> Texts {
        Texts::on(lang, MAC)
    }

    /// As they are on a Mac or elsewhere: `<key>_mac` is there where a text names a key or a part
    /// of the system that a Mac calls something else.
    pub fn on(lang: Lang, mac: bool) -> Texts {
        let json = match lang {
            Lang::En => include_str!("../../../locales/en.json"),
            Lang::Tr => include_str!("../../../locales/tr.json"),
        };
        // A broken catalog fails the tests; people would see the names of the texts.
        Texts { lang, mac, texts: serde_json::from_str(json).unwrap_or_default() }
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.texts.keys().map(String::as_str)
    }

    pub fn has(&self, key: &str) -> bool {
        self.texts.contains_key(key)
    }

    pub fn get(&self, key: &str) -> String {
        let of_a_mac = self.mac.then(|| self.texts.get(&format!("{key}_mac"))).flatten();
        of_a_mac.or_else(|| self.texts.get(key)).map_or(key, String::as_str).to_owned()
    }

    /// The text with its `{places}` filled in.
    pub fn with(&self, key: &str, values: &[(&str, &str)]) -> String {
        // Piece by piece: a value that looks like a place is not filled in again.
        let text = self.get(key);
        let mut out = String::new();
        let mut rest = text.as_str();
        while let Some((before, after)) = rest.split_once('{') {
            out.push_str(before);
            let Some((name, tail)) = after.split_once('}') else { break };
            match values.iter().find(|(n, _)| *n == name) {
                Some((_, value)) => out.push_str(value),
                None => out.push_str(&format!("{{{name}}}")),
            }
            rest = tail;
        }
        out.push_str(rest);
        out
    }
}

/// Text that somebody else wrote, without signs that could move, hide or turn round words on a
/// screen.
pub fn printable(text: &str) -> String {
    let turns = |c: char| matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    text.chars().filter(|c| (!c.is_control() || matches!(c, '\n' | '\t')) && !turns(*c)).collect()
}
