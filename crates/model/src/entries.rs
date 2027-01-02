//! How agents are started, as its page writes and reads it (`adapter-20`).
use std::collections::BTreeMap;

use weavr_client::{AgentEntries, EntryView};
use weavr_types::ChatMode;

use crate::launch::{Choice, of_entry};
use crate::search::fold;

/// The words of a line; one with a space stands in quotes. `None`: a quote has no end.
pub fn words(text: &str) -> Option<Vec<String>> {
    let (mut all, mut word, mut quote) = (Vec::new(), None::<String>, None);
    for c in text.chars() {
        match quote {
            Some(mark) if c == mark => quote = None,
            Some(_) => word.get_or_insert_default().push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => all.extend(word.take()),
            None => word.get_or_insert_default().push(c),
        }
    }
    all.extend(word);
    quote.is_none().then_some(all)
}

/// The same back, for a field.
pub fn line(words: impl IntoIterator<Item = String>) -> String {
    let quoted = |word: String| {
        let needs = word.is_empty() || word.contains(|c: char| c.is_whitespace() || c == '\'' || c == '"');
        let mark = if word.contains('"') { '\'' } else { '"' };
        if needs { format!("{mark}{word}{mark}") } else { word }
    };
    words.into_iter().map(quoted).collect::<Vec<_>>().join(" ")
}

/// `NAME=value` for each.
pub fn variables(text: &str) -> Option<BTreeMap<String, String>> {
    let pair = |word: String| {
        let (name, value) = word.split_once('=')?;
        (!name.is_empty()).then(|| (name.to_owned(), value.to_owned()))
    };
    words(text)?.into_iter().map(pair).collect()
}

pub fn of_variables(variables: &BTreeMap<String, String>) -> String {
    line(variables.iter().map(|(name, value)| format!("{name}={value}")))
}

/// The folder for the login of a second account, beside the one that the tool has by itself.
pub fn second_folder(home: &str, tool: &str, name: &str) -> String {
    let plain = |c: char| if c.is_alphanumeric() { c } else { '-' };
    let name: String = fold(name.trim()).chars().map(plain).collect();
    let name = name.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    let tool = tool.split('-').next().unwrap_or(tool);
    let own = if name.starts_with(tool) { name } else { format!("{tool}-{name}") };
    let sign = if home.contains('\\') { '\\' } else { '/' };
    format!("{}{sign}.{own}", home.trim_end_matches(['\\', '/']))
}

/// The name of the entry with an account of its own that a session with these `args` was started by.
pub fn account_in<'a>(told: &'a AgentEntries, args: &[String]) -> Option<&'a str> {
    let own = told.entries.iter().filter(|view| view.own);
    let mut own = own.filter(|view| {
        let folder = view.home_variable.as_ref().and_then(|name| Some((name, view.entry.variables.get(name)?)));
        folder.is_some_and(|(name, folder)| !folder.is_empty() && args.contains(&format!("{name}={folder}")))
    });
    own.next().map(|view| view.entry.name.as_str())
}

/// Whether anything was set for it, so that the service has to start it by its entry.
pub fn is_set(view: &EntryView, all: Option<ChatMode>) -> bool {
    let one = &view.entry;
    let may = one.may.or(all).is_some_and(|mode| view.modes.contains(&mode));
    let words = one.program.is_some() || one.model.is_some() || one.effort.is_some();
    view.own || may || words || one.opens_as_chat || !one.args.is_empty() || !one.variables.is_empty()
}

/// What a new terminal offers, with the entries of its person: those that are turned off are not
/// there, and one that they added stands below its tool.
pub fn offered(mut choices: Vec<Choice>, kept: &AgentEntries) -> Vec<Choice> {
    for view in &kept.entries {
        let id = &view.entry.id;
        let there = choices.iter().position(|choice| choice.id == *id);
        if view.entry.off || !view.installed {
            choices.retain(|choice| choice.id != *id);
        } else if is_set(view, kept.may) {
            match there {
                Some(at) => choices[at] = of_entry(view),
                None => {
                    let tool = choices.iter().rposition(|choice| choice.tool == view.entry.tool);
                    choices.insert(tool.map_or(choices.len(), |at| at + 1), of_entry(view));
                }
            }
        }
    }
    choices
}

/// The page of whoever makes a tool, for one that is not installed (E-4).
pub fn page_of(tool: &str) -> Option<&'static str> {
    Some(match tool {
        "claude-code" => "https://code.claude.com/docs",
        "codex" => "https://github.com/openai/codex",
        "antigravity" => "https://antigravity.google",
        "opencode" => "https://opencode.ai",
        "copilot" => "https://github.com/github/copilot-cli",
        "cursor" => "https://cursor.com/cli",
        "gemini" => "https://github.com/google-gemini/gemini-cli",
        "qwen" => "https://github.com/QwenLM/qwen-code",
        "goose" => "https://github.com/block/goose",
        "kimi" => "https://github.com/MoonshotAI/kimi-cli",
        "cline" => "https://github.com/cline/cline",
        _ => return None,
    })
}

/// The name for people of the tool of an entry.
pub fn name_of_tool<'a>(kept: &'a AgentEntries, tool: &str) -> &'a str {
    let own = kept.entries.iter().find(|view| !view.own && view.entry.tool == tool);
    own.map_or("", |view| view.entry.name.as_str())
}
