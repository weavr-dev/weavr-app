//! Brings a mod or a design in: from a folder of this computer or from GitHub. It is copied, and
//! nothing of it runs (`mods-1` M-1).
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use weavr_app_model::design::Design;
use weavr_app_model::gallery;
use weavr_app_model::mods::{Manifest, Source, Wrong};

use super::outside::{of_windows, run, run_while};
use super::store::{Decided, Kind, Store, files_in, print, read_in};
use crate::ui::unsent::patiently;

const MOST_FILES: usize = 400;
const LARGEST: u64 = 20 << 20;
const LARGEST_DOWNLOAD: &str = "52428800";
const TIME: Duration = Duration::from_secs(90);

/// What may be in a folder, all folders in it counted as well.
#[derive(Clone, Copy)]
struct Most {
    entries: usize,
    bytes: u64,
}

/// A mod is a small part of what is unpacked: the whole repository it is in.
const MOST_UNPACKED: Most = Most { entries: 20_000, bytes: 500 << 20 };
/// Between two looks at what is unpacked already.
const LOOK: Duration = Duration::from_millis(100);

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

/// A copy that was looked at and waits in the workshop.
struct Copied {
    id: String,
    is_design: bool,
    /// There is one with its id, and it takes the place of that one.
    was_there: bool,
    new: PathBuf,
    place: PathBuf,
}

/// What is ready to be put in place. Until then nothing has changed for what is here.
pub struct Ready {
    all: Vec<Copied>,
    /// The mods that come from elsewhere than the ones known by their ids: they begin anew.
    pub anew: Vec<String>,
    store: Store,
    workshop: Workshop,
}

/// It was not put in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotPlaced {
    pub why: Trouble,
    /// The mod that was to be replaced and is here as before.
    pub still_there: Option<String>,
}

/// Looks at what is there and copies it, but not to its place yet. `root` is Weavr's own folder, and
/// `nearby` one that stands for GitHub in a test. It takes a moment.
pub fn prepare(wish: &Wish, root: &Path, here: &Decided, nearby: Option<&Path>) -> Result<Ready, Trouble> {
    let workshop = Workshop::new(root).map_err(not_saved)?;
    let work = Work { wish, here, store: Store::new(root), workshop: &workshop.0 };
    let all = match &wish.source {
        Source::Folder(folder) => {
            let folder = PathBuf::from(folder);
            if !folder.is_absolute() || !folder.is_dir() {
                return Err(Trouble::NoFolder);
            }
            copy(&folder, &work)?
        }
        Source::GitHub { owner, repository, folder, at } => {
            if let Some(nearby) = nearby {
                let there = nearby.join(owner).join(repository);
                if !there.is_dir() {
                    return Err(Trouble::Unreachable);
                }
                copy(&there.join(folder), &work)?
            } else {
                download(owner, repository, at.as_deref(), &workshop.0)?;
                copy_from_archive(folder, &work)?
            }
        }
    };
    Ok(Ready { all, anew: Vec::new(), store: Store::new(root), workshop })
}

impl Ready {
    pub fn mods(&self) -> impl Iterator<Item = &str> {
        self.all.iter().filter(|one| !one.is_design).map(|one| one.id.as_str())
    }

    /// Puts each into its place, whole or not at all. Whoever calls it has forgotten what was decided
    /// about those that begin anew; what the ones before them kept goes here.
    pub fn place(self) -> Result<Brought, NotPlaced> {
        for one in &self.all {
            self.place_one(one).map_err(|(e, is_back)| {
                let still_there = (is_back && !one.is_design).then(|| one.id.clone());
                NotPlaced { why: not_saved(e), still_there }
            })?;
        }
        let mut mods: Vec<_> = self.mods().map(str::to_owned).collect();
        mods.sort();
        Ok(match self.all.iter().find(|one| one.is_design) {
            Some(design) => Brought::Design(design.id.clone(), mods),
            None => Brought::Mod(mods.remove(0)),
        })
    }

    /// If it fails it says whether the one before is there as it was.
    fn place_one(&self, one: &Copied) -> Result<(), (std::io::Error, bool)> {
        let aside = |what: &str| self.workshop.0.join(format!("{what}-{}-{}", one.is_design, one.id));
        let (kept, old) = (self.store.data_file(&one.id), aside("old"));
        let begins_anew = !one.is_design && self.anew.contains(&one.id);
        let has_kept = match begins_anew.then(|| put_at(&kept, &aside("kept"))) {
            None => false,
            Some(Ok(())) => true,
            Some(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => false,
            Some(Err(e)) => return Err((e, one.was_there)),
        };
        let moved = if one.was_there { put_at(&one.place, &old).map_err(|e| (e, true)) } else { Ok(()) };
        let done =
            moved.and_then(|()| put_at(&one.new, &one.place).map_err(|e| (e, one.was_there && put_at(&old, &one.place).is_ok())));
        if done.is_err() && has_kept {
            let _ = put_at(&aside("kept"), &kept);
        }
        done
    }
}

/// Unpacks what was downloaded and takes over `folder` of it.
fn copy_from_archive(folder: &str, work: &Work) -> Result<Vec<Copied>, Trouble> {
    let whole = unpack(work.workshop, MOST_UNPACKED)?;
    let wanted = whole.join(folder);
    // Not through a link in the archive.
    let inside = wanted.canonicalize().ok().zip(whole.canonicalize().ok()).is_some_and(|(a, b)| a.starts_with(b));
    if !inside || !wanted.is_dir() {
        return Err(Trouble::NoFolder);
    }
    copy(&wanted, work)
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

/// Whether there is no more in the folder than that. Links are not followed.
fn is_within(folder: &Path, most: Most) -> bool {
    let (mut entries, mut bytes) = (0, 0);
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            // Not as the folder has it: that may not know yet how long a new file is.
            let data = path.symlink_metadata().ok();
            entries += 1;
            bytes += data.as_ref().filter(|data| data.is_file()).map_or(0, std::fs::Metadata::len);
            if entries > most.entries || bytes > most.bytes {
                return false;
            }
            if data.is_some_and(|data| data.is_dir()) {
                folders.push(path);
            }
        }
    }
    true
}

/// The files of the archive, in a folder of the workshop, as long as there are not too many.
fn unpack(workshop: &Path, most: Most) -> Result<PathBuf, Trouble> {
    let whole = workshop.join("whole");
    std::fs::create_dir(&whole).map_err(not_saved)?;
    // It writes nothing outside of the folder it is in, and one top folder is taken off.
    let mut tar = Command::new(of_windows("tar"));
    tar.current_dir(&whole).args(["-xzf", "../archive.tar.gz", "--strip-components", "1"]);
    let mut looked = Instant::now();
    let goes_on = || {
        if looked.elapsed() < LOOK {
            return true;
        }
        let is_within = is_within(&whole, most);
        looked = Instant::now();
        is_within
    };
    let done = run_while(tar, Vec::new(), TIME, 1 << 20, goes_on).map_err(not_saved)?;
    if !is_within(&whole, most) {
        return Err(Trouble::TooLarge);
    }
    // A link it could not make is no reason to give up: links are not copied anyway.
    let any = std::fs::read_dir(&whole).is_ok_and(|mut all| all.next().is_some());
    if done.cut || !any { Err(Trouble::Nothing) } else { Ok(whole) }
}

/// The mod that is there, or the design with the mods that came with it and are not here yet.
fn copy(from: &Path, work: &Work) -> Result<Vec<Copied>, Trouble> {
    // A repository can hold both. What was offered is what comes in (I-1).
    if work.wish.is_design != Some(true) && from.join(Manifest::FILE).is_file() {
        return Ok(vec![copy_one::<Manifest>(from, work)?]);
    }
    if work.wish.is_design == Some(false) || !from.join(Design::FILE).is_file() {
        return Err(Trouble::Nothing);
    }
    let mut all = vec![copy_one::<Design>(from, work)?];
    for entry in std::fs::read_dir(from.join(Manifest::FOLDER)).into_iter().flatten().flatten() {
        let Ok(manifest) = read_in::<Manifest>(&entry.path()) else { continue };
        // One that is here already stays as it is.
        let is_here = work.store.folder::<Manifest>().join(&manifest.id).exists();
        if !is_here && !all.iter().any(|one| !one.is_design && one.id == manifest.id) {
            all.push(copy_one::<Manifest>(&entry.path(), work)?);
        }
    }
    Ok(all)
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

/// Copies one into the workshop, if it may take its place.
fn copy_one<T: Kind>(from: &Path, work: &Work) -> Result<Copied, Trouble> {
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
    Ok(Copied { id, is_design, was_there, new, place })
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
    fn no_more_is_unpacked_than_there_may_be() {
        let root = home("most");
        let whole = home("most-whole");
        std::fs::create_dir_all(whole.join("shop/src")).unwrap();
        for n in 0..9 {
            std::fs::write(whole.join(format!("shop/src/{n}")), [b'x'; 100]).unwrap();
        }
        let takes = |entries, bytes| {
            let workshop = Workshop::new(&root).unwrap();
            let mut tar = Command::new(of_windows("tar"));
            tar.current_dir(&whole).arg("-czf").arg(workshop.0.join(ARCHIVE)).arg("shop");
            assert!(tar.status().unwrap().success());
            unpack(&workshop.0, Most { entries, bytes }).map(drop)
        };
        // Nine files and the folder that holds them.
        assert_eq!(takes(10, 900), Ok(()));
        assert_eq!((takes(9, 900), takes(10, 899)), (Err(Trouble::TooLarge), Err(Trouble::TooLarge)));
        for folder in [root, whole] {
            std::fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn a_mod_and_a_design_come_out_of_an_archive_of_github() {
        let root = home("archive");
        let take = |folder: &str| {
            let workshop = Workshop::new(&root).unwrap();
            as_github_packs(&workshop.0);
            let wish = Wish { source: Source::Folder(String::new()), is_design: None, sure: false, listed: false };
            let (here, store) = (Decided::default(), Store::new(&root));
            let all = copy_from_archive(folder, &Work { wish: &wish, here: &here, store, workshop: &workshop.0 })?;
            Ready { all, anew: Vec::new(), store: Store::new(&root), workshop }.place().map_err(|not| not.why)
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
