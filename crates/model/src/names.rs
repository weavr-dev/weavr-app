//! What a terminal is called on the screen. While nobody gave it a name, an agent in it says more
//! than the shell it was typed into: `claude`, not `cmd-3`. The same rule as in the terminal
//! interface; commands and teammates keep using the terminal's own name.
use std::collections::{HashMap, HashSet};

use weavr_types::{Alias, AliasError, Provider, default_name};

use crate::tree::Terminal;

/// A browser is called after itself and its system, `Chrome · Windows`: the first says enough
/// where there is little room.
pub fn short_browser(label: &str) -> &str {
    label.split(" · ").next().map(str::trim).filter(|name| !name.is_empty()).unwrap_or(label)
}

/// Why this cannot be the name of a terminal, as a text of the catalog. The service has the same rule
/// and gives one reason for all of it.
pub fn why_no_name(text: &str) -> Option<&'static str> {
    match Alias::given(text) {
        Ok(_) => None,
        Err(AliasError::LooksLikeId) => Some("refused.name_is_id"),
        Err(_) => Some("refused.name"),
    }
}

/// Two letters for a thing that has a name and no picture: `SA` for `shop-api`, `DO` for `docs`.
pub fn two_letters(name: &str) -> String {
    let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    let first = words.next().unwrap_or(name);
    let letters: String = match words.next() {
        Some(second) => first.chars().take(1).chain(second.chars().take(1)).collect(),
        None => first.chars().take(2).collect(),
    };
    letters.to_uppercase()
}

/// The short name of a tool: its command, or made from its name.
fn short(tool: &str) -> Option<Alias> {
    match Provider::ALL.into_iter().find(|p| p.name() == tool) {
        Some(provider) => Alias::from_text(provider.program()),
        None => Alias::from_text(&tool.to_lowercase()),
    }
}

/// Whether the service gave this name because nobody else did.
fn given(alias: &str) -> bool {
    Alias::new(alias).is_ok_and(|a| a.is_numbered(&default_name()))
}

/// The names after agents, by terminal. One stays with its terminal for as long as the agent
/// does, and is never the name of another terminal: a command would reach that one. `ended`:
/// names of some that ended and are still shown; they stay as they are.
pub fn of_agents(
    before: &HashMap<String, String>,
    terminals: &[Terminal],
    ended: &HashMap<String, String>,
) -> HashMap<String, String> {
    let own: HashSet<&str> = terminals.iter().map(|t| t.name.as_str()).collect();
    let after = |t: &&Terminal| t.agent.is_some() && given(&t.name);
    let mut names = ended.clone();
    for terminal in terminals.iter().filter(after) {
        if let Some(name) = before.get(&terminal.id).filter(|name| !own.contains(name.as_str())) {
            names.insert(terminal.id.clone(), name.clone());
        }
    }
    let mut taken: HashSet<String> = own.iter().map(|name| (*name).to_owned()).chain(names.values().cloned()).collect();
    for terminal in terminals.iter().filter(after) {
        if names.contains_key(&terminal.id) {
            continue;
        }
        if let Some(tool) = terminal.agent.as_deref().and_then(short) {
            let name = tool.free(|n| taken.contains(n)).to_string();
            taken.insert(name.clone());
            names.insert(terminal.id.clone(), name);
        }
    }
    names
}
