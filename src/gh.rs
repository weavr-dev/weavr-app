//! GitHub's own program `gh`, which its owner has logged in, for one of its logins. All of it waits,
//! so it belongs on another thread than the window's.
//!
//! Which login `gh` uses by itself stays as it is, for other programs of its owner go by it. So
//! another one is not switched to: `gh` gets the key of that login for this one start, from itself and
//! in its environment. Nobody else sees that key, no error names it, and it is written down nowhere.
use std::fmt;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

pub use weavr_app_model::gh::{Accounts, login_is_good};

use crate::mods::outside;

const PROGRAM: &str = "gh";
const HOST: &str = "github.com";
/// Where `gh` looks for a key before it looks into its own.
const KEYS: [&str; 2] = ["GH_TOKEN", "GITHUB_TOKEN"];
/// GitHub is asked whether each login still holds.
const ASKING: Duration = Duration::from_secs(30);
const MOST: usize = 2 << 20;

/// Why nobody knows the logins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// `gh` is not installed.
    Program,
    /// It said nothing that can be read.
    Answer,
}

/// Why it did not run to its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// `gh` is not installed.
    NoProgram,
    /// `gh` has no such login; it tells capital letters apart, so it is to be written as in `accounts`.
    NoLogin,
    /// It took longer than it may, or said too much.
    TooLong,
    /// The system did not start it.
    NotStarted(io::ErrorKind),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::NoProgram => write!(f, "the program `{PROGRAM}` was not found"),
            Failure::NoLogin => write!(f, "`{PROGRAM}` has no such login"),
            Failure::TooLong => write!(f, "`{PROGRAM}` took too long, or said too much"),
            Failure::NotStarted(why) => write!(f, "`{PROGRAM}` could not be started: {why}"),
        }
    }
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Missing::Program => Failure::NoProgram.fmt(f),
            Missing::Answer => write!(f, "`{PROGRAM}` did not say which logins it has"),
        }
    }
}

/// What it said. A `code` other than 0 is an answer too: the reason is in `err` then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

/// The logins that `gh` has at github.com. An empty list if it has none.
pub fn accounts() -> Result<Accounts, Missing> {
    accounts_of(Path::new(PROGRAM))
}

/// Runs `gh` with these arguments, for this login of it, or for the one it uses by itself.
pub fn run(login: Option<&str>, args: &[&str], limit: Duration) -> Result<Output, Failure> {
    run_of(Path::new(PROGRAM), login, args, limit)
}

fn accounts_of(program: &Path) -> Result<Accounts, Missing> {
    let ask = |more: &[&str]| {
        let mut command = own(program);
        command.args(["auth", "status", "--hostname", HOST]).args(more);
        said(command, ASKING).map_err(|why| if why == Failure::NoProgram { Missing::Program } else { Missing::Answer })
    };
    let answer = ask(&["--json", "hosts"])?;
    if let Some(accounts) = Accounts::read(&answer.out) {
        return Ok(accounts);
    }
    if !answer.err.contains("unknown flag") {
        return if answer.err.contains("not logged in") { Ok(Accounts::default()) } else { Err(Missing::Answer) };
    }
    // Some versions say it as an error where a login does not hold.
    let answer = ask(&[])?;
    Ok(Accounts::read_words(&format!("{}\n{}", answer.out, answer.err)))
}

fn run_of(program: &Path, login: Option<&str>, args: &[&str], limit: Duration) -> Result<Output, Failure> {
    let begun = Instant::now();
    let mut command = Command::new(program);
    command.args(args);
    if let Some(login) = login {
        Key::of(program, login, limit)?.lend(&mut command);
    }
    said(command, limit.saturating_sub(begun.elapsed()))
}

/// `gh` with what it keeps itself, whatever stands in our environment.
fn own(program: &Path) -> Command {
    let mut command = Command::new(program);
    for key in KEYS {
        command.env_remove(key);
    }
    command
}

fn said(mut command: Command, limit: Duration) -> Result<Output, Failure> {
    outside::full_path(&mut command);
    let done = outside::run(command, Vec::new(), limit, MOST).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => Failure::NoProgram,
        why => Failure::NotStarted(why),
    })?;
    if done.cut {
        return Err(Failure::TooLong);
    }
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Ok(Output { code: done.code, out: text(&done.out), err: text(&done.err) })
}

/// The key of one login, for one start of `gh`. It cannot be printed.
pub(crate) struct Key(String);

impl Key {
    pub(crate) fn of_login(login: &str, limit: Duration) -> Result<Key, Failure> {
        Key::of(Path::new(PROGRAM), login, limit)
    }

    fn of(program: &Path, login: &str, limit: Duration) -> Result<Key, Failure> {
        if !login_is_good(login) {
            return Err(Failure::NoLogin);
        }
        let mut command = own(program);
        command.args(["auth", "token", "--hostname", HOST, "--user", login]);
        let answer = said(command, limit)?;
        // What it says otherwise goes nowhere: it could hold a part of the key.
        let key = Some(answer.out.trim()).filter(|key| answer.code == Some(0) && !key.is_empty());
        key.map(|key| Key(key.to_owned())).ok_or(Failure::NoLogin)
    }

    pub(crate) fn lend(&self, command: &mut Command) {
        for key in KEYS {
            command.env_remove(key);
        }
        command.env(KEYS[0], &self.0).env("GH_HOST", HOST);
    }

    /// Whether somebody who reads this has the key.
    pub(crate) fn is_in(&self, said: &[u8]) -> bool {
        said.windows(self.0.len()).any(|part| part == self.0.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::path::PathBuf;

    const LIMIT: Duration = Duration::from_secs(20);

    /// Something that stands in for `gh`: it has the logins deniz and elif, and tells what it was
    /// started with.
    struct StandIn(PathBuf);

    impl StandIn {
        fn new(name: &str, windows: &str, unix: &str) -> StandIn {
            let folder = std::env::temp_dir().join(format!("weavr-gh-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let (file, script) = if cfg!(windows) {
                ("gh.cmd", format!("@echo off\r\n{}\r\n", windows.replace('\n', "\r\n")))
            } else {
                ("gh", format!("#!/bin/sh\n{unix}\n"))
            };
            std::fs::write(folder.join(file), script).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(folder.join(file), std::fs::Permissions::from_mode(0o700)).unwrap();
            }
            StandIn(folder.join(file))
        }

        fn with_two(name: &str) -> StandIn {
            StandIn::new(
                name,
                "if not \"%1 %2\"==\"auth token\" goto other\nif \"%6\"==\"elif\" (echo key-of-elif) else (echo no key-of-nobody 1>&2 & exit /b 1)\n\
                 exit /b 0\n:other\necho %* [%GH_TOKEN%] [%GH_HOST%]",
                "if [ \"$1 $2\" != 'auth token' ]; then echo \"$* [$GH_TOKEN] [$GH_HOST]\"; exit 0; fi\n\
                 [ \"$6\" = elif ] && echo key-of-elif && exit 0\necho 'no key-of-nobody' >&2; exit 1",
            )
        }
    }

    impl Drop for StandIn {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    #[test]
    fn it_runs_as_the_login_that_was_asked_for_and_switches_nothing() {
        let gh = StandIn::with_two("as");
        let done = run_of(&gh.0, Some("elif"), &["api", "user"], LIMIT).unwrap();
        assert_eq!((done.code, done.out.trim()), (Some(0), "api user [key-of-elif] [github.com]"));
    }

    #[test]
    fn a_login_it_does_not_have_runs_nothing() {
        let gh = StandIn::with_two("none");
        for login in ["can", "ELIF", "--help", "elif x", ""] {
            assert_eq!(run_of(&gh.0, Some(login), &["api", "user"], LIMIT), Err(Failure::NoLogin), "{login}");
        }
    }

    #[test]
    fn a_key_is_found_in_what_was_said() {
        let gh = StandIn::with_two("found");
        let key = Key::of(&gh.0, "elif", LIMIT).unwrap();
        assert!(key.is_in(b"x key-of-elif\n") && !key.is_in(b"key-of-") && !key.is_in(b""));
    }

    #[test]
    fn no_failure_says_what_it_heard() {
        let gh = StandIn::with_two("quiet");
        let why = run_of(&gh.0, Some("can"), &["api", "user"], LIMIT).unwrap_err();
        assert!(!format!("{why} {why:?}").contains("key"), "{why:?}");
    }

    #[test]
    fn without_it_that_is_said() {
        let nowhere = Path::new("weavr-no-such-gh");
        assert_eq!(accounts_of(nowhere), Err(Missing::Program));
        assert_eq!(run_of(nowhere, None, &["api"], LIMIT), Err(Failure::NoProgram));
        assert_eq!(run_of(nowhere, Some("elif"), &["api"], LIMIT), Err(Failure::NoProgram));
    }

    #[test]
    fn an_earlier_version_is_asked_in_its_own_words() {
        let gh = StandIn::new(
            "old",
            "if \"%5\"==\"--json\" (echo unknown flag: --json 1>&2 & exit /b 1)\n\
             echo   x Logged in to github.com account elif (keyring)\necho   - Active account: true",
            "[ \"$5\" = --json ] && { echo 'unknown flag: --json' >&2; exit 1; }\n\
             echo '  x Logged in to github.com account elif (keyring)'; echo '  - Active account: true'",
        );
        assert_eq!(accounts_of(&gh.0), Ok(Accounts { logins: vec!["elif".into()], active: Some("elif".into()) }));
    }

    #[test]
    fn it_takes_no_longer_than_it_may() {
        let gh = StandIn::new("slow", "ping -n 20 127.0.0.1 >nul", "exec sleep 20");
        let begun = Instant::now();
        assert_eq!(run_of(&gh.0, None, &["api"], Duration::from_millis(300)), Err(Failure::TooLong));
        assert!(begun.elapsed() < Duration::from_secs(10));
    }

    #[cfg(unix)]
    #[test]
    fn it_and_what_it_starts_are_looked_for_where_the_person_has_theirs() {
        let gh = StandIn::new("path", "", "printf %s \"$PATH\"");
        let path = outside::absolute(&weavr_client::search_path()).into_string().unwrap();
        assert_eq!(run_of(&gh.0, None, &["api"], LIMIT).unwrap().out, path);
        assert_eq!(said(own(&gh.0), LIMIT).unwrap().out, path);
    }

    /// With the real one, read-only: `cargo test gh -- --ignored`.
    #[test]
    #[ignore = "asks GitHub with the logins of whoever runs it"]
    fn each_login_of_the_real_one_is_who_it_says() {
        let before = accounts().unwrap();
        for login in &before.logins {
            let said = run(Some(login), &["api", "user", "--jq", ".login"], LIMIT).unwrap();
            assert!(said.code == Some(0) && said.out.trim() == login.as_str(), "it answered as somebody else");
        }
        assert!(before == accounts().unwrap(), "the active one is another now");
        assert!(!before.logins.is_empty());
    }
}
