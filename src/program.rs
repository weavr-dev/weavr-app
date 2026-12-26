//! This program itself: which build it is, and whether an update has put another one in its place
//! while it runs. A running program goes on with its old file, so nothing ends; the new one is
//! used the next time the app starts.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use weavr_app_model::mods::Version;

/// `<version>+<commit>`; a copy built by hand has only the version.
pub const BUILD: &str = env!("WEAVR_BUILD");

pub const NAME: &str = "weavr-app";

/// The number of this build, which a mod can ask for.
pub fn version() -> Version {
    Version::read(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
}

/// The licences of everything that is built in.
pub const NOTICES: &str = include_str!(concat!(env!("OUT_DIR"), "/notices.txt"));

/// Writes them where the person's own text viewer can open them; whole or not at all, because
/// another window may be doing the same.
pub fn notices_file() -> std::io::Result<PathBuf> {
    let file = std::env::temp_dir().join("Weavr-licences.txt");
    if std::fs::read(&file).is_ok_and(|there| there == NOTICES.as_bytes()) {
        return Ok(file);
    }
    let new = file.with_extension(format!("{}.new", std::process::id()));
    std::fs::write(&new, NOTICES)?;
    std::fs::rename(&new, &file).inspect_err(|_| drop(std::fs::remove_file(&new)))?;
    Ok(file)
}

/// Answers `--version` for the updater, which reads it through a pipe. `true`: that was all.
pub fn told_version(argument: Option<&std::ffi::OsStr>) -> bool {
    let asked = argument.is_some_and(|a| a == "--version");
    if asked {
        let _ = writeln!(std::io::stdout(), "{NAME} {BUILD}");
    }
    asked
}

#[derive(Clone, PartialEq)]
struct Stamp(Option<SystemTime>, u64);

/// The file this program was started from.
#[derive(Clone)]
pub struct Program {
    path: PathBuf,
    seen: Option<Stamp>,
}

impl Program {
    /// To be called at the start, before anything can replace the file.
    pub fn this() -> std::io::Result<Program> {
        Ok(Program::at(std::env::current_exe()?))
    }

    pub fn at(path: PathBuf) -> Program {
        let seen = stamp(&path);
        Program { path, seen }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The build in the file, if the file is another one than at the last look. A file that is
    /// missing or does not answer yet is looked at again the next time.
    pub fn replaced(&mut self, build_of: impl Fn(&Path) -> Option<String>) -> Option<String> {
        let now = stamp(&self.path)?;
        if self.seen.as_ref() == Some(&now) {
            return None;
        }
        let build = build_of(&self.path)?;
        self.seen = Some(now);
        Some(build)
    }

    /// Starts the file as it is now, beside this program.
    pub fn start(&self) -> std::io::Result<()> {
        Command::new(&self.path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop)
    }
}

fn stamp(path: &Path) -> Option<Stamp> {
    let data = std::fs::metadata(path).ok()?;
    Some(Stamp(data.modified().ok(), data.len()))
}

/// Asks a program which build it is. It takes a moment.
pub fn build_of(program: &Path) -> Option<String> {
    let out = Command::new(program).arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    build_in(&String::from_utf8(out.stdout).ok()?)
}

fn build_in(said: &str) -> Option<String> {
    let build = said.trim().strip_prefix(NAME)?.strip_prefix(' ')?;
    (!build.is_empty() && !build.contains(char::is_whitespace)).then(|| build.to_owned())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn only_another_file_is_asked_and_only_once() {
        let path = std::env::temp_dir().join(format!("weavr-app-program-{}", std::process::id()));
        std::fs::write(&path, "one").unwrap();
        let mut program = Program::at(path.clone());
        let new = |_: &Path| Some("0.2.0+bbbbbbb".to_owned());
        assert_eq!(program.replaced(new), None, "the file it was started from");

        std::fs::write(&path, "another").unwrap();
        assert_eq!(program.replaced(|_| None), None, "it does not answer yet");
        assert_eq!(program.replaced(new).as_deref(), Some("0.2.0+bbbbbbb"));
        assert_eq!(program.replaced(new), None);

        std::fs::remove_file(&path).unwrap();
        assert_eq!(program.replaced(new), None, "an uninstalled app is no news");
    }

    #[test]
    fn a_build_is_read_only_from_this_program() {
        assert_eq!(build_in("weavr-app 0.1.0+abcdef1\r\n").as_deref(), Some("0.1.0+abcdef1"));
        for other in ["weavr-core 0.1.0+abcdef1", "weavr-app", "weavr-app ", "", "weavr-app 1 2"] {
            assert_eq!(build_in(other), None, "{other}");
        }
    }
}
