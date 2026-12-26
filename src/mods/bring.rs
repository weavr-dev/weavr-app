//! Brings a mod or a design in: from a folder of this computer or from GitHub. It is copied, and
//! nothing of it runs (`mods-1` M-1).
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use weavr_app_model::design::Design;
use weavr_app_model::gallery;
use weavr_app_model::mods::{Manifest, Source, Wrong};

use super::outside::{of_windows, run};
use super::store::{Decided, Kind, Store, files_in, print, read_in};
use crate::ui::unsent::patiently;

const MOST_FILES: usize = 400;
const LARGEST: u64 = 20 << 20;
const LARGEST_DOWNLOAD: &str = "52428800";
const TIME: Duration = Duration::from_secs(90);

/// What is to be brought in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wish {
    pub source: Source,
    /// Whether it was offered as a design. `None`: nobody said, and its files do.
    pub is_design: Option<bool>,
    /// Somebody said yes to replacing the copy that is here.
    pub sure: bool,
    /// It is a mod that was chosen in the public gallery.
    pub listed: bool,
}

/// Why somebody is asked before the copy that is here is replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InTheWay {
    Changed,
    /// It is from the same place, and nobody noted what it was like when it came.
    NotNoted,
    /// It is another one with the same id, from there. Empty if nobody knows.
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// What was typed is neither a folder nor a place on GitHub.
    Address,
    NoFolder,
    /// There is no `mod.json` and no `design.json`.
    Nothing,
    Wrong(Wrong),
    TooLarge,
    Unreachable,
    NotSaved(String),
    /// The id of what is here, and whether that is a design.
    InTheWay(String, bool, InTheWay),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Brought {
    Mod(String),
    /// With the mods that came with it and were not here yet.
    Design(String, Vec<String>),
}

/// A folder of our own that goes when we are done.
struct Workshop(PathBuf);

impl Workshop {
    fn new(root: &Path) -> std::io::Result<Workshop> {
        // Beside where it goes: a rename needs the same drive.
        let folder = root.join(format!("mods-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder)?;
        Ok(Workshop(folder))
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn not_saved(e: std::io::Error) -> Trouble {
    Trouble::NotSaved(e.to_string())
}

/// Windows renames no folder while a program has one of its files open, as a virus scanner does for
/// a moment. Nobody waits for this but the one who pressed, so it may take two seconds.
fn put_at(from: &Path, to: &Path) -> std::io::Result<()> {
    patiently(&[20, 40, 80, 160, 300, 600, 800], || std::fs::rename(from, to))
}

struct Work<'a> {
    wish: &'a Wish,
    /// What is known about the copies that are here.
    here: &'a Decided,
    store: Store,
    workshop: &'a Path,
}

/// Brings in what is there. `root` is Weavr's own folder, and `nearby` one that stands for GitHub
/// in a test. It takes a moment.
pub fn bring(wish: &Wish, root: &Path, here: &Decided, nearby: Option<&Path>) -> Result<Brought, Trouble> {
    let workshop = Workshop::new(root).map_err(not_saved)?;
    let work = Work { wish, here, store: Store::new(root), workshop: &workshop.0 };
    match &wish.source {
        Source::Folder(folder) => {
            let folder = PathBuf::from(folder);
            if !folder.is_absolute() || !folder.is_dir() {
                return Err(Trouble::NoFolder);
            }
            put(&folder, &work)
        }
        Source::GitHub { owner, repository, folder, at } => {
            if let Some(nearby) = nearby {
                let there = nearby.join(owner).join(repository);
                return if there.is_dir() { put(&there.join(folder), &work) } else { Err(Trouble::Unreachable) };
            }
            download(owner, repository, at.as_deref(), &workshop.0)?;
            put_archive(folder, &work)
        }
    }
}

/// Unpacks what was downloaded and takes over `folder` of it.
fn put_archive(folder: &str, work: &Work) -> Result<Brought, Trouble> {
    let whole = unpack(work.workshop)?;
    let wanted = whole.join(folder);
    // Not through a link in the archive.
    let inside = wanted.canonicalize().ok().zip(whole.canonicalize().ok()).is_some_and(|(a, b)| a.starts_with(b));
    if !inside || !wanted.is_dir() {
        return Err(Trouble::NoFolder);
    }
    put(&wanted, work)
}

/// The files of a repository as GitHub packs them.
const ARCHIVE: &str = "archive.tar.gz";

fn download(owner: &str, repository: &str, at: Option<&str>, workshop: &Path) -> Result<(), Trouble> {
    let archive = workshop.join(ARCHIVE);
    let address = format!("https://codeload.github.com/{owner}/{repository}/tar.gz/{}", at.unwrap_or("HEAD"));
    let mut curl = Command::new(of_windows("curl"));
    curl.args(["--disable", "--silent", "--show-error", "--fail", "--location", "--proto", "=https"]);
    curl.args(["--max-time", "80", "--max-filesize", LARGEST_DOWNLOAD, "--output"]).arg(&archive).arg(address);
    let done = run(curl, Vec::new(), TIME, 100_000).map_err(|_| Trouble::Unreachable)?;
    match done.code {
        Some(0) if !done.cut => Ok(()),
        Some(63) => Err(Trouble::TooLarge),
        // It answered, and there is no such place.
        Some(22) => Err(Trouble::NoFolder),
        _ => Err(Trouble::Unreachable),
    }
}

/// The files of the archive, in a folder of the workshop.
fn unpack(workshop: &Path) -> Result<PathBuf, Trouble> {
    let whole = workshop.join("whole");
    std::fs::create_dir(&whole).map_err(not_saved)?;
    // It writes nothing outside of the folder it is in, and one top folder is taken off.
    let mut tar = Command::new(of_windows("tar"));
    tar.current_dir(&whole).args(["-xzf", "../archive.tar.gz", "--strip-components", "1"]);
    let done = run(tar, Vec::new(), TIME, 1 << 20).map_err(not_saved)?;
    // A link it could not make is no reason to give up: links are not copied anyway.
    let any = std::fs::read_dir(&whole).is_ok_and(|mut all| all.next().is_some());
    if done.cut || !any { Err(Trouble::Nothing) } else { Ok(whole) }
}

fn put(from: &Path, work: &Work) -> Result<Brought, Trouble> {
    // A repository can hold both. What was offered is what comes in (I-1).
    if work.wish.is_design != Some(true) && from.join(Manifest::FILE).is_file() {
        return put_one::<Manifest>(from, work).map(Brought::Mod);
    }
    if work.wish.is_design == Some(false) || !from.join(Design::FILE).is_file() {
        return Err(Trouble::Nothing);
    }
    let id = put_one::<Design>(from, work)?;
    let mut with = Vec::new();
    for entry in std::fs::read_dir(from.join(Manifest::FOLDER)).into_iter().flatten().flatten() {
        let Ok(manifest) = read_in::<Manifest>(&entry.path()) else { continue };
        // One that is here already stays as it is.
        if !work.store.folder::<Manifest>().join(&manifest.id).exists() {
            with.push(put_one::<Manifest>(&entry.path(), work)?);
        }
    }
    with.sort();
    Ok(Brought::Design(id, with))
}

/// Whether somebody has to be asked before the copy with this id is replaced (U-4, U-5).
fn in_the_way(id: &str, is_design: bool, place: &Path, work: &Work) -> Option<InTheWay> {
    let (from, noted) = work.here.came(id, is_design);
    let new = gallery::origin(&work.wish.source.words(), id, is_design);
    match (from, noted) {
        (Some(from), noted) if new.is_some_and(|new| new.is_same_place(&from)) => match noted {
            None => Some(InTheWay::NotNoted),
            Some(noted) => (print(place).as_deref() != Some(noted)).then_some(InTheWay::Changed),
        },
        (from, _) => Some(InTheWay::Other(from.map(|from| from.short()).unwrap_or_default())),
    }
}

/// Copies one into its place, whole or not at all.
fn put_one<T: Kind>(from: &Path, work: &Work) -> Result<String, Trouble> {
    let Work { store, workshop, .. } = work;
    let what = read_in::<T>(from).map_err(Trouble::Wrong)?;
    let id = what.id().to_owned();
    let files = files_in(from);
    if files.len() > MOST_FILES || files.iter().map(|(_, _, data)| data.len()).sum::<u64>() > LARGEST {
        return Err(Trouble::TooLarge);
    }
    let place = store.folder::<T>().join(&id);
    let was_there = place.symlink_metadata().is_ok();
    let is_design = T::FOLDER == Design::FOLDER;
    if let Some(why) = in_the_way(&id, is_design, &place, work).filter(|_| was_there && !work.wish.sure) {
        return Err(Trouble::InTheWay(id, is_design, why));
    }
    let new = workshop.join(format!("{}-{id}", T::FOLDER));
    std::fs::create_dir_all(&new).map_err(not_saved)?;
    for (name, path, _) in files {
        let to = new.join(name);
        to.parent().map(std::fs::create_dir_all).transpose().map_err(not_saved)?;
        std::fs::copy(path, to).map_err(not_saved)?;
    }
    std::fs::create_dir_all(store.folder::<T>()).map_err(not_saved)?;
    let old = workshop.join(format!("old-{}-{id}", T::FOLDER));
    if was_there {
        put_at(&place, &old).map_err(not_saved)?;
    }
    if let Err(e) = put_at(&new, &place) {
        if was_there {
            let _ = put_at(&old, &place);
        }
        return Err(not_saved(e));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    /// What GitHub sends: everything in one folder named after the repository and the commit, and a
    /// first entry that is no file (`pax_global_header`), which `git archive` writes as well.
    fn as_github_packs(workshop: &Path) {
        let mut git = Command::new("git");
        git.current_dir(env!("CARGO_MANIFEST_DIR"));
        git.args(["archive", "--format=tar.gz", "--prefix=weavr-app-0a1b2c3/", "-o"]).arg(workshop.join(ARCHIVE));
        assert!(git.args(["HEAD", "gallery", "README.md"]).status().unwrap().success());
    }

    fn home(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("weavr-app-bring-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn a_mod_and_a_design_come_out_of_an_archive_of_github() {
        let root = home("archive");
        let take = |folder: &str| {
            let workshop = Workshop::new(&root).unwrap();
            as_github_packs(&workshop.0);
            let wish = Wish { source: Source::Folder(String::new()), is_design: None, sure: false, listed: false };
            let (here, store) = (Decided::default(), Store::new(&root));
            put_archive(folder, &Work { wish: &wish, here: &here, store, workshop: &workshop.0 })
        };
        assert_eq!(take("gallery/mods/to-do"), Ok(Brought::Mod("to-do".into())));
        let there = Store::new(&root).folder::<Manifest>().join("to-do");
        let mut files: Vec<_> = std::fs::read_dir(&there).unwrap().map(|f| f.unwrap().file_name()).collect();
        files.sort();
        assert_eq!(files, ["main.js", "mod.json"], "its files and nothing else of the repository");
        assert!(matches!(take("gallery/designs/harbour"), Ok(Brought::Design(id, _)) if id == "harbour"));
        assert_eq!(take("gallery"), Err(Trouble::Nothing));
        assert_eq!(take("gallery/mods/none"), Err(Trouble::NoFolder));
        let left = std::fs::read_dir(&root).unwrap().flatten().any(|f| f.file_name().to_string_lossy().starts_with("mods-new"));
        assert!(!left, "the archive goes when it is done");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
