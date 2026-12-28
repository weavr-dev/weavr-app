//! Pull requests and issues that a message names (`conversation-7`): GitHub's own notation
//! `owner/repository#123`, what is offered for it, and where it leads. What GitHub says and what a
//! message says was written by somebody else: only what has exactly the right shape counts.
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::gh::{Accounts, login_is_good};
use crate::search::fold;
use crate::text::printable;
use crate::writing::List;

/// So many are offered at once; typing brings the others.
pub const MOST: usize = 50;
/// So many repositories are asked for.
const REPOSITORIES: usize = 5;
const LONGEST_NAME: usize = 100;
const LONGEST_TITLE: usize = 200;
const MOST_DIGITS: usize = 10;

/// A repository at github.com. There is none with a name that GitHub would not give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repository {
    owner: String,
    name: String,
}

impl Repository {
    pub fn new(owner: &str, name: &str) -> Option<Repository> {
        let good = login_is_good(owner) && !owner.ends_with('-');
        let signs = name.bytes().all(|b| b < 128 && part_of_repository(b.into()));
        let good = good && signs && (1..=LONGEST_NAME).contains(&name.len()) && !matches!(name, "." | "..");
        good.then(|| Repository { owner: owner.to_owned(), name: name.to_owned() })
    }

    /// `example/shop`.
    pub fn name(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    pub fn parts(&self) -> (&str, &str) {
        (&self.owner, &self.name)
    }

    fn is(&self, other: &Repository) -> bool {
        self.name().eq_ignore_ascii_case(&other.name())
    }

    /// From the address of a remote, as git writes it.
    fn of_remote(url: &str) -> Option<Repository> {
        let (host, path) = match url.split_once("://") {
            Some((scheme, rest)) => {
                let known = ["https", "http", "ssh", "git"].iter().any(|s| scheme.eq_ignore_ascii_case(s));
                rest.split_once('/').filter(|_| known)?
            }
            None => url.split_once(':')?,
        };
        let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
        let host = host.split_once(':').map_or(host, |(host, _)| host);
        if !["github.com", "ssh.github.com", "www.github.com"].iter().any(|h| host.eq_ignore_ascii_case(h)) {
            return None;
        }
        let (owner, name) = path.trim_matches('/').split_once('/')?;
        Repository::new(owner, name.strip_suffix(".git").unwrap_or(name))
    }
}

fn part_of_repository(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

/// A pull request or an issue: GitHub counts both together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Number {
    pub repository: Repository,
    pub number: u64,
}

impl Number {
    /// As it stands in a message.
    pub fn written(&self) -> String {
        format!("{}#{}", self.repository.name(), self.number)
    }

    /// As a reader sees it.
    pub fn short(&self) -> String {
        format!("{}#{}", self.repository.name, self.number)
    }

    /// GitHub leads on from here if it is a pull request.
    pub fn address(&self) -> String {
        format!("https://github.com/{}/issues/{}", self.repository.name(), self.number)
    }
}

/// Those that a text names, each as a word of its own.
pub fn numbers_in(text: &str) -> Vec<(Range<usize>, Number)> {
    text.match_indices('#').filter_map(|(at, _)| number_at(text, at)).collect()
}

fn number_at(text: &str, sign: usize) -> Option<(Range<usize>, Number)> {
    let before = &text[..sign];
    let name = &before[before.trim_end_matches(part_of_repository).len()..];
    let before = before[..before.len() - name.len()].strip_suffix('/')?;
    let owner = &before[before.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).len()..];
    let begins = match before[..before.len() - owner.len()].chars().next_back() {
        None => true,
        Some(c) => List::Numbers.opens_after(Some(c)) || matches!(c, ',' | ';'),
    };
    let after = &text[sign + 1..];
    let digits = &after[..after.find(|c: char| !c.is_ascii_digit()).unwrap_or(after.len())];
    let mut rest = after[digits.len()..].chars();
    let ends = match rest.next() {
        Some('.') => !rest.next().is_some_and(char::is_alphanumeric),
        Some(c) => !c.is_alphanumeric() && !matches!(c, '_' | '-' | '/' | '#'),
        None => true,
    };
    if !begins || !ends || digits.starts_with('0') || !(1..=MOST_DIGITS).contains(&digits.len()) {
        return None;
    }
    let number = Number { repository: Repository::new(owner, name)?, number: digits.parse().ok()? };
    Some((sign - name.len() - 1 - owner.len()..sign + 1 + digits.len(), number))
}

/// The text as a reader sees it, and where the numbers stand in it.
pub fn shortened(text: &str) -> (String, Vec<(Range<usize>, Number)>) {
    let (mut out, mut there, mut done) = (String::with_capacity(text.len()), Vec::new(), 0);
    for (at, number) in numbers_in(text) {
        out.push_str(&text[done..at.start]);
        let start = out.len();
        out.push_str(&number.short());
        there.push((start..out.len(), number));
        done = at.end;
    }
    out.push_str(&text[done..]);
    (out, there)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    PullRequest,
    Draft,
    Issue,
}

/// One that is open at GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    pub number: Number,
    pub kind: Kind,
    pub title: String,
    /// `None`: GitHub does not know them any more.
    pub author: Option<String>,
    /// When it was opened, as GitHub writes it: a later time is a greater text.
    pub at: String,
}

/// Those that fit what was typed after the sign, the newest first. Digits are the beginning of a
/// number; anything else begins words of the title.
pub fn filter<'a>(typed: &str, all: &'a [Open]) -> Vec<&'a Open> {
    let digits = !typed.is_empty() && typed.bytes().all(|b| b.is_ascii_digit());
    let typed = fold(typed);
    let words: Vec<&str> = typed.split(['-', '_']).filter(|w| !w.is_empty()).collect();
    let fits = |o: &&Open| {
        if digits {
            return o.number.number.to_string().starts_with(&typed);
        }
        let title = fold(&o.title);
        let begins = |word: &&str| title.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(*word));
        typed.is_empty() || !words.is_empty() && words.iter().all(begins)
    };
    let mut found: Vec<&Open> = all.iter().filter(fits).collect();
    found.sort_by(|a, b| b.at.cmp(&a.at));
    found.sort_by_key(|o| digits && o.number.number.to_string() != typed);
    found.truncate(MOST);
    found
}

/// What GitHub is asked about one repository, with `$owner` and `$name`.
pub const QUESTION: &str = "query($owner:String!,$name:String!){repository(owner:$owner,name:$name){nameWithOwner \
     pullRequests(states:OPEN,first:50,orderBy:{field:CREATED_AT,direction:DESC}){nodes{number title isDraft createdAt author{login}}} \
     issues(states:OPEN,first:50,orderBy:{field:CREATED_AT,direction:DESC}){nodes{number title createdAt author{login}}}}}";

/// What it answered. `Some(None)`: this login sees no such repository. `None`: it is no answer.
pub fn answer(said: &str) -> Option<Option<Vec<Open>>> {
    let said: Value = serde_json::from_str(said).ok()?;
    let there = said.get("data")?.get("repository")?;
    let name = there["nameWithOwner"].as_str().and_then(|name| name.split_once('/'));
    // It may have another name by now.
    let Some(repository) = name.and_then(|(owner, name)| Repository::new(owner, name)) else { return Some(None) };
    let nodes = |what: &str| there[what]["nodes"].as_array().cloned().unwrap_or_default();
    let of =
        |nodes: Vec<Value>, issue: bool| nodes.into_iter().filter_map(|node| one(node, issue, &repository)).collect::<Vec<_>>();
    let mut all = of(nodes("pullRequests"), false);
    all.extend(of(nodes("issues"), true));
    Some(Some(all))
}

fn one(node: Value, issue: bool, repository: &Repository) -> Option<Open> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Node {
        number: u64,
        title: String,
        #[serde(default)]
        is_draft: bool,
        created_at: String,
        author: Option<Author>,
    }
    #[derive(Deserialize)]
    struct Author {
        login: String,
    }
    let node = Node::deserialize(node).ok()?;
    let author = node.author.map(|a| a.login);
    if node.number == 0 || author.as_ref().is_some_and(|login| !login_is_good(login)) {
        return None;
    }
    let kind = match (issue, node.is_draft) {
        (true, _) => Kind::Issue,
        (false, true) => Kind::Draft,
        (false, false) => Kind::PullRequest,
    };
    let number = Number { repository: repository.clone(), number: node.number };
    Some(Open { number, kind, title: one_line(&node.title), author, at: node.created_at })
}

/// A title on one line that is not longer than anybody reads, without signs that nobody sees.
fn one_line(title: &str) -> String {
    let unseen = |c: char| matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{ad}');
    let clean = printable(&title.replace(['\n', '\r', '\t'], " ")).replace(unseen, "");
    let line = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(LONGEST_TITLE) {
        None => line,
        Some(_) => line.chars().take(LONGEST_TITLE - 1).chain(['…']).collect(),
    }
}

/// The remotes at github.com in the settings of a git folder: `origin`, `upstream`, then the rest.
pub fn remotes(settings: &str) -> Vec<Repository> {
    let mut all: Vec<(String, Repository)> = Vec::new();
    let mut remote: Option<String> = None;
    for line in settings.lines().map(str::trim) {
        if let Some(section) = line.strip_prefix('[') {
            let name = section.split_once(']').and_then(|(name, _)| name.split_once(char::is_whitespace));
            let name = name.filter(|(kind, _)| kind.eq_ignore_ascii_case("remote"));
            remote = name.map(|(_, name)| name.trim().trim_matches('"').to_owned());
            continue;
        }
        let (Some(remote), Some((key, value))) = (&remote, line.split_once('=')) else { continue };
        if key.trim().eq_ignore_ascii_case("url")
            && let Some(repository) = Repository::of_remote(value.trim().trim_matches('"'))
        {
            all.push((remote.clone(), repository));
        }
    }
    all.sort_by_key(|(name, _)| match name.as_str() {
        "origin" => 0,
        "upstream" => 1,
        _ => 2,
    });
    all.into_iter().map(|(_, repository)| repository).collect()
}

/// Where the file `.git` of a worktree or a submodule in this folder says that git keeps its things.
pub fn folder_of_git(folder: &Path, said: &str) -> Option<PathBuf> {
    let there = said.trim().strip_prefix("gitdir:")?.trim();
    Some(folder.join(there))
}

/// The first few of them, each once.
pub fn some(all: impl Iterator<Item = Repository>) -> Vec<Repository> {
    let mut out: Vec<Repository> = Vec::new();
    for repository in all {
        if out.len() < REPOSITORIES && !out.iter().any(|r| r.is(&repository)) {
            out.push(repository);
        }
    }
    out
}

/// The login of `gh` that is asked with: one's own as `gh` writes it, or the one it uses by itself.
pub fn login_for<'a>(accounts: &'a Accounts, me: &str) -> Option<&'a str> {
    let own = accounts.logins.iter().find(|login| login.eq_ignore_ascii_case(me));
    own.or(accounts.active.as_ref()).map(String::as_str)
}
