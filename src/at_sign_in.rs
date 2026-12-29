//! The entry with which the system starts Weavr when its owner signs in (`session-13`): in the
//! registry of Windows, and in a file on a Mac. The system has the truth, so it is asked every
//! time. All of it waits, so it belongs on another thread than the window's.
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use weavr_app_model::at_sign_in::{Found, LABEL, SERVICE, Starts, is_off, line, property_list, starts_in, value_in};
use weavr_app_model::mac::MAC;

use crate::mods::outside::{Done, of_windows, run};
use crate::program::NAME;

/// Whether this start is only for the service.
pub fn only_the_service(argument: Option<&OsStr>) -> bool {
    argument.is_some_and(|a| a == SERVICE)
}

pub trait System: Send + Sync {
    fn read(&self) -> io::Result<Found>;
    /// Whether it worked only [`System::read`] says.
    fn write(&self, starts: Starts);
}

/// Whether this copy can have such an entry.
#[derive(Clone, Default)]
pub enum Here {
    /// Not on this system.
    #[default]
    Nowhere,
    /// A copy somebody built, or one with a data folder of its own: the entry would start something
    /// else than what is open.
    NotInstalled,
    Yes(Arc<dyn System>),
}

pub fn here(program: &Path) -> Here {
    if !cfg!(windows) && !MAC {
        return Here::Nowhere;
    }
    let own_data = std::env::var_os("WEAVR_HOME").is_some();
    let Some(path) = program.to_str().filter(|_| !own_data && is_installed(program)) else { return Here::NotInstalled };
    match std::env::var_os("HOME") {
        Some(home) if MAC => Here::Yes(Arc::new(Agent::new(path, &Path::new(&home).join("Library/LaunchAgents")))),
        _ if MAC => Here::NotInstalled,
        _ => Here::Yes(Arc::new(Registry::new(path, r"HKCU\Software\Microsoft\Windows\CurrentVersion", r"\Explorer"))),
    }
}

/// Whether the installer put it there. An update keeps the name of the program; one that it moved
/// out of the way has another. Whoever takes Weavr away has to take the entry along, too.
fn is_installed(program: &Path) -> bool {
    let exe = std::env::consts::EXE_SUFFIX;
    let named = program.file_name().is_some_and(|name| name.eq_ignore_ascii_case(format!("{NAME}{exe}")));
    let others = [format!("weavr-core{exe}"), if cfg!(windows) { "uninstall.ps1".into() } else { "weavr".into() }];
    let built = program.with_file_name("deps").is_dir();
    named && !built && others.iter().all(|other| program.with_file_name(other).is_file())
}

/// The name of the value.
const VALUE: &str = "Weavr";
/// Windows says that a longer line does not run.
const LONGEST: usize = 260;
const TIME: Duration = Duration::from_secs(10);
const MOST: usize = 1 << 20;

/// `Run` of this person: no administrator, and nothing that runs by itself.
pub struct Registry {
    program: String,
    run: String,
    /// Where Windows notes what a person turned off in its settings. It is only read.
    approved: String,
}

impl Registry {
    pub fn new(program: &str, key: &str, explorer: &str) -> Registry {
        let approved = format!(r"{key}{explorer}\StartupApproved\Run");
        Registry { program: program.into(), run: format!(r"{key}\Run"), approved }
    }

    fn reg(&self, words: &[&str]) -> io::Result<Done> {
        let mut command = Command::new(of_windows("reg"));
        command.args(words);
        let done = run(command, Vec::new(), TIME, MOST)?;
        if done.cut { Err(io::ErrorKind::TimedOut.into()) } else { Ok(done) }
    }
}

impl System for Registry {
    fn read(&self) -> io::Result<Found> {
        if self.reg(&["query", &self.run, "/v", VALUE])?.code != Some(0) {
            // It says the same where nothing can be read at all.
            let readable = self.reg(&["query", r"HKCU\Software"])?.code == Some(0);
            return if readable { Ok(Found::default()) } else { Err(io::ErrorKind::PermissionDenied.into()) };
        }
        let mut starts = Starts::Other;
        for one in [Starts::Service, Starts::Window] {
            // It compares the line itself: what it writes has lost letters.
            let line = line(&self.program, one).unwrap_or_default();
            let same = self.reg(&["query", &self.run, "/f", &line, "/d", "/e"])?;
            if value_in(&same.out, VALUE).is_some() {
                starts = one;
            }
        }
        let approval = self.reg(&["query", &self.approved, "/v", VALUE])?;
        Ok(Found { starts, off: value_in(&approval.out, VALUE).is_some_and(is_off) })
    }

    fn write(&self, starts: Starts) {
        let _ = match line(&self.program, starts) {
            Some(line) if line.encode_utf16().count() > LONGEST => return,
            Some(line) => self.reg(&["add", &self.run, "/v", VALUE, "/t", "REG_SZ", "/d", &line, "/f"]),
            None => self.reg(&["delete", &self.run, "/v", VALUE, "/f"]),
        };
    }
}

/// A launch agent of this person. macOS reads it at the next login; nothing is told to load it now.
pub struct Agent {
    program: String,
    file: PathBuf,
}

impl Agent {
    pub fn new(program: &str, folder: &Path) -> Agent {
        Agent { program: program.into(), file: folder.join(format!("{LABEL}.plist")) }
    }

    /// Whole or not at all.
    fn put(&self, text: &str) -> io::Result<()> {
        if let Some(folder) = self.file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = self.file.with_extension("new");
        std::fs::write(&new, text)?;
        std::fs::rename(&new, &self.file).inspect_err(|_| drop(std::fs::remove_file(&new)))
    }
}

impl System for Agent {
    fn read(&self) -> io::Result<Found> {
        let starts = match std::fs::read(&self.file) {
            Ok(text) => starts_in(&String::from_utf8_lossy(&text), &self.program),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Starts::Nothing,
            Err(e) => return Err(e),
        };
        Ok(Found { starts, off: false })
    }

    fn write(&self, starts: Starts) {
        let _ = match property_list(&self.program, starts) {
            Some(text) => self.put(&text),
            None => std::fs::remove_file(&self.file),
        };
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("weavr-sign-in {name} {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn only_the_whole_word_starts_the_service_alone() {
        assert!(only_the_service(Some(OsStr::new("--service"))));
        for other in [None, Some("--services"), Some("C:\\code\\--service"), Some("")] {
            assert!(!only_the_service(other.map(OsStr::new)), "{other:?}");
        }
    }

    #[test]
    fn ac_7_only_what_the_installer_put_there_is_installed() {
        let folder = folder("installed");
        let name = |name: &str| folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let program = name("weavr-app");
        let files = [program.clone(), name("weavr-core"), name("weavr"), folder.join("uninstall.ps1")];
        files.iter().for_each(|file| std::fs::write(file, "").unwrap());
        assert!(is_installed(&program));
        assert!(!is_installed(&name("weavr-app.old-20261229")), "what an update moved out of the way");
        std::fs::create_dir(folder.join("deps")).unwrap();
        assert!(!is_installed(&program), "a build");
        std::fs::remove_dir(folder.join("deps")).unwrap();
        std::fs::remove_file(name("weavr-core")).unwrap();
        assert!(!is_installed(&program), "no service");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn ac_8_a_mac_gets_a_file_and_loses_it_again() {
        let folder = folder("agents");
        let agents = folder.join("Library/LaunchAgents");
        let agent = Agent::new("/Users/deniz/My Programs/weavr-app", &agents);
        let starts = |agent: &Agent| agent.read().unwrap().starts;
        assert_eq!(starts(&agent), Starts::Nothing);
        for wanted in [Starts::Service, Starts::Window, Starts::Service] {
            agent.write(wanted);
            assert_eq!(starts(&agent), wanted);
        }
        let file = agents.join("dev.weavr.app.plist");
        if MAC {
            assert!(Command::new("plutil").args(["-lint", "-s"]).arg(&file).status().unwrap().success());
        }
        assert_eq!(starts(&Agent::new("/opt/weavr-app", &agents)), Starts::Other);
        std::fs::write(agents.join("org.example.other.plist"), "").unwrap();
        agent.write(Starts::Nothing);
        assert_eq!(starts(&agent), Starts::Nothing);
        let left: Vec<_> = std::fs::read_dir(&agents).unwrap().map(|file| file.unwrap().file_name()).collect();
        assert_eq!(left, ["org.example.other.plist"]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// A key of its own, gone with the test, also when it fails.
    #[cfg(windows)]
    struct Key(String);

    #[cfg(windows)]
    impl Drop for Key {
        fn drop(&mut self) {
            let _ = Command::new(of_windows("reg")).args(["delete", &self.0, "/f"]).output();
        }
    }

    /// With the real registry, but never with the real `Run`: whoever tests this has a computer, too.
    #[cfg(windows)]
    #[test]
    fn ac_4_the_registry_says_what_starts() {
        let key = Key(format!(r"HKCU\Software\weavr-app-test-{}", std::process::id()));
        let of = |program: &str| Registry::new(program, &key.0, "");
        // Letters that the console of no language has all of.
        let ours = of(r"C:\Users\Şule Ağır İğde ー\Programs\weavr\weavr-app.exe");
        let found = |registry: &Registry| registry.read().unwrap();
        let on = |starts| Found { starts, off: false };
        assert_eq!(found(&ours), on(Starts::Nothing));
        ours.write(Starts::Nothing);
        for wanted in [Starts::Service, Starts::Window, Starts::Service] {
            ours.write(wanted);
            assert_eq!(found(&ours), on(wanted));
        }
        // Not only `reg.exe` understands it so: another reader sees the very line.
        let script =
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8; [Console]::Write((Get-ItemProperty -LiteralPath $env:KEY).Weavr)";
        let mut other = Command::new(of_windows(r"WindowsPowerShell\v1.0\powershell"));
        other
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("KEY", format!("Registry::{}", ours.run.replace("HKCU", "HKEY_CURRENT_USER")));
        let seen = String::from_utf8(other.output().unwrap().stdout).unwrap();
        assert_eq!(Some(seen.trim_start_matches('\u{feff}').to_owned()), line(&ours.program, Starts::Service));
        assert_eq!(found(&of(r"C:\Users\Sule Ağır İğde ー\Programs\weavr\weavr-app.exe")), on(Starts::Other));

        // Turned off in the settings of Windows. Writing the entry again does not take that back.
        let approve = |byte: &str| {
            let words = ["add", &ours.approved, "/v", VALUE, "/t", "REG_BINARY", "/d", byte, "/f"];
            assert_eq!(ours.reg(&words).unwrap().code, Some(0));
        };
        approve("030000000000000000000000");
        ours.write(Starts::Window);
        assert_eq!(found(&ours), Found { starts: Starts::Window, off: true });
        approve("020000000000000000000000");
        assert_eq!(found(&ours), on(Starts::Window));

        // Another program's entry stays, also one that starts the same.
        let line = line(&ours.program, Starts::Service).unwrap();
        assert_eq!(ours.reg(&["add", &ours.run, "/v", "Weavr Notes", "/d", &line, "/f"]).unwrap().code, Some(0));
        assert_eq!(found(&ours), on(Starts::Window));
        ours.write(Starts::Nothing);
        assert_eq!(found(&ours), on(Starts::Nothing));
        let left = ours.reg(&["query", &ours.run]).unwrap().out;
        assert!(value_in(&left, "Weavr Notes").is_some() && value_in(&left, VALUE).is_none());

        let long = of(&format!(r"C:\{}\weavr-app.exe", "a".repeat(260)));
        long.write(Starts::Service);
        assert_eq!(found(&long), on(Starts::Nothing), "Windows would not run it");
    }
}
