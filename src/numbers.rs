//! The open pull requests and issues of the projects somebody works in (`conversation-7`), from `gh`
//! on this computer. All of it waits, so it belongs on another thread than the window's.
use std::path::{Path, PathBuf};
use std::time::Duration;

use weavr_app_model::gh::Accounts;
use weavr_app_model::numbers::{Open, QUESTION, Repository, answer, folder_of_git, login_for, remotes, some};

use crate::gh::{self, Failure, Missing, Output};

const LIMIT: Duration = Duration::from_secs(20);
/// Settings of git are not longer; what is, is none.
const LONGEST: u64 = 1 << 20;

/// Where it comes from. In tests something else says it.
pub trait Github: Send + Sync {
    fn repositories(&self, folders: &[PathBuf]) -> Vec<Repository> {
        some(folders.iter().flat_map(|folder| remotes_of(folder)))
    }

    fn accounts(&self) -> Result<Accounts, Missing> {
        gh::accounts()
    }

    fn run(&self, login: &str, args: &[&str]) -> Result<Output, Failure> {
        gh::run(Some(login), args, LIMIT)
    }
}

pub struct Gh;

impl Github for Gh {}

/// Why there is no list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    NoRepository,
    NoProgram,
    NoLogin,
    NoAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Of `gh`, with which GitHub was asked.
    pub login: String,
    pub all: Vec<Open>,
    /// The first repository of which GitHub said nothing.
    pub missing: Option<String>,
}

/// Asks about the repositories of these folders, as `me` if `gh` has that login.
pub fn ask(github: &dyn Github, me: &str, folders: &[PathBuf]) -> Result<Listed, Why> {
    let repositories = github.repositories(folders);
    if repositories.is_empty() {
        return Err(Why::NoRepository);
    }
    let accounts = github.accounts().map_err(|why| match why {
        Missing::Program => Why::NoProgram,
        Missing::Answer => Why::NoAnswer,
    })?;
    let login = login_for(&accounts, me).ok_or(Why::NoLogin)?;
    let one = |repository: &Repository| {
        let (owner, name) = repository.parts();
        let (question, owner, name) = (format!("query={QUESTION}"), format!("owner={owner}"), format!("name={name}"));
        let said = github.run(login, &["api", "graphql", "-f", &question, "-f", &owner, "-f", &name]);
        // It ends with an error also where GitHub answered that there is no such repository.
        said.map(|said| answer(&said.out))
    };
    let answers: Vec<_> = std::thread::scope(|scope| {
        let all: Vec<_> = repositories.iter().map(|repository| scope.spawn(move || one(repository))).collect();
        all.into_iter().map(|one| one.join().unwrap_or(Ok(None))).collect()
    });
    if answers.contains(&Err(Failure::NoProgram)) {
        return Err(Why::NoProgram);
    }
    let answers: Vec<_> = answers.into_iter().map(|said| said.unwrap_or(None)).collect();
    if answers.iter().all(Option::is_none) {
        return Err(Why::NoAnswer);
    }
    let mut listed = Listed { login: login.to_owned(), all: Vec::new(), missing: None };
    for (repository, said) in repositories.iter().zip(answers) {
        let Some(open) = said.flatten() else {
            listed.missing.get_or_insert_with(|| repository.name());
            continue;
        };
        for one in open {
            // Two remotes can lead to one repository that got another name.
            if listed.all.iter().all(|o| o.number != one.number) {
                listed.all.push(one);
            }
        }
    }
    Ok(listed)
}

/// The remotes at github.com of the project that this folder is in.
fn remotes_of(folder: &Path) -> Vec<Repository> {
    let Some(settings) = folder.ancestors().find_map(settings_in) else { return Vec::new() };
    read(&settings).map(|settings| remotes(&settings)).unwrap_or_default()
}

/// Where git keeps the settings of the project that begins in this folder.
fn settings_in(folder: &Path) -> Option<PathBuf> {
    let git = folder.join(".git");
    if git.is_dir() {
        return Some(git.join("config"));
    }
    let git = folder_of_git(folder, &read(&git)?)?;
    // A worktree has them in common with the others.
    let common = read(&git.join("commondir")).map(|there| git.join(there.trim()));
    Some(common.unwrap_or(git).join("config"))
}

fn read(file: &Path) -> Option<String> {
    let there = std::fs::metadata(file).ok()?;
    (there.is_file() && there.len() <= LONGEST).then(|| std::fs::read_to_string(file).ok()).flatten()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const SHOP: &str = "[remote \"origin\"]\n\turl = https://github.com/example/shop.git\n";

    fn names(folders: &[PathBuf]) -> Vec<String> {
        Gh.repositories(folders).iter().map(Repository::name).collect()
    }

    /// AC-9: also from a folder further down, and in a worktree.
    #[test]
    fn the_repository_of_a_folder_is_found() {
        let root = std::env::temp_dir().join(format!("weavr-numbers-{}", std::process::id()));
        let write = |file: &str, text: &str| {
            let file = root.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        write("shop/.git/config", SHOP);
        write("shop/src/prices/list.txt", "");
        write("shop/.git/worktrees/two/commondir", "../..\n");
        write("two/.git", &format!("gitdir: {}\n", root.join("shop/.git/worktrees/two").display()));
        write("plain/notes.txt", "");
        for there in ["shop", "shop/src/prices", "two"] {
            assert_eq!(names(&[root.join(there)]), ["example/shop"], "{there}");
        }
        assert_eq!(names(&[root.join("shop"), root.join("two")]), ["example/shop"], "each once");
        assert_eq!(names(&[root.join("nowhere")]), [""; 0]);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// With the real one, read-only: `cargo test numbers -- --ignored`.
    #[test]
    #[ignore = "asks GitHub with the login of whoever runs it"]
    fn github_answers_the_question() {
        struct Here;
        impl Github for Here {
            fn repositories(&self, _: &[PathBuf]) -> Vec<Repository> {
                Repository::new("weavr-dev", "weavr-app").into_iter().collect()
            }
        }
        let listed = ask(&Here, "", &[]).unwrap();
        assert!(listed.missing.is_none(), "it was not seen");
    }
}
