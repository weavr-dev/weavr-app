//! GitHub's own program `gh`, as far as it can be decided without starting it: whose logins it has,
//! and what a mod may start it with.
use serde::Deserialize;
use serde_json::Value;

use crate::text::printable;

/// No name of an account on GitHub is longer.
const LONGEST: usize = 39;

/// The logins that `gh` has at github.com.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Accounts {
    /// Each as `gh` writes it.
    pub logins: Vec<String>,
    /// The one it uses when nobody says another one.
    pub active: Option<String>,
}

/// The name of an account, and nothing that a program could take for an option or for two words.
pub fn login_is_good(login: &str) -> bool {
    let signs = login.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    signs && login.len() <= LONGEST && login.starts_with(|c: char| c.is_ascii_alphanumeric())
}

/// Whether a program that a mod names is this one.
pub fn is_gh(program: &str) -> bool {
    let name = program.to_ascii_lowercase();
    [".exe", ".cmd"].iter().find_map(|end| name.strip_suffix(end)).unwrap_or(&name) == "gh"
}

/// A mod works on GitHub. Who is logged in, and how `gh` itself is set up, stays with its owner.
pub fn for_a_mod(args: &[String]) -> Result<(), String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let is_let = match words[..] {
        [] | ["--version" | "--help"] => true,
        ["auth" | "alias" | "extension" | "extensions" | "ext", ..] => false,
        ["config", "get" | "list", ..] => !words.contains(&"oauth_token"),
        ["config", ..] => false,
        // Else a command could hide behind an option.
        [first, ..] => !first.is_empty() && !first.starts_with('-'),
    };
    if !is_let {
        let name = words.iter().find(|word| !word.starts_with('-')).unwrap_or(&"");
        return Err(format!("`gh {}` is not for mods; weavr.logins() says which logins there are", printable(name)));
    }
    let short = |word: &str| word.starts_with('-') && !word.starts_with("--") && word.contains('q');
    let picks = words.iter().any(|word| word.starts_with("--jq") || short(word));
    let of_ours =
        |word: &str| word.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| w.eq_ignore_ascii_case("env"));
    if picks && words.iter().any(|word| of_ours(word)) {
        return Err("`env` in a jq expression is not for mods".to_owned());
    }
    Ok(())
}

impl Accounts {
    fn of(all: impl Iterator<Item = (String, bool)>) -> Accounts {
        let mut accounts = Accounts::default();
        for (login, is_active) in all.filter(|(login, _)| login_is_good(login)) {
            if is_active {
                accounts.active = Some(login.clone());
            }
            if !accounts.logins.contains(&login) {
                accounts.logins.push(login);
            }
        }
        accounts
    }

    /// From `gh auth status --json hosts`.
    pub fn read(said: &str) -> Option<Accounts> {
        #[derive(Deserialize)]
        struct One {
            login: String,
            #[serde(default)]
            active: bool,
        }
        let said: Value = serde_json::from_str(said).ok()?;
        let hosts = said.get("hosts")?.as_object()?;
        let here = hosts.get("github.com").and_then(Value::as_array).into_iter().flatten();
        Some(Accounts::of(here.filter_map(|one| One::deserialize(one).ok()).map(|one| (one.login, one.active))))
    }

    /// From `gh auth status` of versions that write it for people only.
    pub fn read_words(said: &str) -> Accounts {
        let mut all: Vec<(String, bool)> = Vec::new();
        for line in said.lines() {
            let named = line.split_once(" github.com account ").or_else(|| line.split_once(" github.com as "));
            if let Some(login) = named.and_then(|(_, rest)| rest.split_whitespace().next()) {
                all.push((login.to_owned(), false));
            } else if let Some((_, is_active)) = all.last_mut().filter(|_| line.trim() == "- Active account: true") {
                *is_active = true;
            }
        }
        // Before 2.40 there was one login, and nothing was said about it.
        if let [(_, is_active)] = &mut all[..] {
            *is_active = true;
        }
        Accounts::of(all.into_iter())
    }
}
