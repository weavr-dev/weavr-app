//! What `git` knows of the folders of the terminals. It is only asked: nothing is committed, fetched
//! or written, and nothing that a repository names in its own settings is started. All of it waits,
//! so it belongs on another thread than the window's.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub use weavr_app_model::diff::{File, Row};
use weavr_app_model::diff::{Tree, all_new, numstat, rows, trees};

use crate::mods::outside;

const LIMIT: Duration = Duration::from_secs(15);
const MOST: usize = 4 << 20;
/// Larger new files are named and not read.
const LARGEST: u64 = 1 << 20;
/// So many files of one checkout are listed.
const MOST_FILES: usize = 100;
/// So many new files of a checkout are read for their number of lines.
const COUNTED: usize = 30;
/// What a repository without a commit is compared with.
const NOTHING: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const NO_EXTERNAL: &str = "--no-ext-diff";
const NO_TEXTCONV: &str = "--no-textconv";
/// Nobody looks into them: they have settings of their own.
const SUBMODULES: &str = "--ignore-submodules=dirty";
/// So many are asked at once.
const AT_ONCE: usize = 8;
const NOWHERE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// One checkout with something that the main line does not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkout {
    pub folder: PathBuf,
    pub branch: Option<String>,
    /// The commit it is compared with.
    pub base: String,
    pub files: Vec<File>,
    /// How many more there are.
    pub more: usize,
    /// The repository names programs for git to run: its files were not compared.
    pub closed: bool,
    /// Git did not answer, or said more than can be taken: what changed is not known.
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    /// The folder of its first checkout.
    pub folder: PathBuf,
    pub checkouts: Vec<Checkout>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diff {
    Rows(Vec<Row>),
    NotText,
    TooLarge,
    Failed,
}

fn git(folder: &Path, words: &[&str]) -> Option<(Option<i32>, Vec<u8>, bool)> {
    let mut command = Command::new("git");
    // A file's name is that and no pattern.
    command.args(["--no-optional-locks", "--no-pager", "--literal-pathspecs"]);
    // A repository that fetches its files when they are needed would call its server, by a command of
    // its own. And nothing of our environment says which repository is meant.
    command.env("GIT_NO_LAZY_FETCH", "1");
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        command.env_remove(name);
    }
    // What a repository or a person chose must not change what is read: with `diff.submodule=diff` git
    // compares inside submodules with their own settings, and `suppressBlankEmpty` ends a hunk early.
    let own = ["core.fsmonitor=false", &format!("core.hooksPath={NOWHERE}"), "core.quotepath=false"];
    for setting in own.into_iter().chain(["diff.submodule=short", "diff.suppressBlankEmpty=false"]) {
        command.args(["-c", setting]);
    }
    command.args(words).current_dir(folder);
    outside::full_path(&mut command);
    let done = outside::run(command, Vec::new(), LIMIT, MOST).ok()?;
    Some((done.code, done.out, done.cut))
}

/// What it wrote, if it went well.
fn said(folder: &Path, words: &[&str]) -> Option<String> {
    let (code, out, cut) = git(folder, words)?;
    (code == Some(0) && !cut).then(|| String::from_utf8_lossy(&out).into_owned())
}

/// The commit where the checkout left the main line: what is not there yet is seen, committed or not.
fn base(folder: &Path) -> String {
    let head = said(folder, &["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"]);
    let names = head.as_deref().map(str::trim).into_iter().chain(["origin/main", "origin/master", "main", "master"]);
    let left = names.filter_map(|name| said(folder, &["merge-base", "HEAD", name])).next();
    let here = || said(folder, &["rev-parse", "--verify", "-q", "HEAD"]);
    left.or_else(here).map_or_else(|| NOTHING.to_owned(), |commit| commit.trim().to_owned())
}

/// Whether the repository names a filter of its own, which git would start to compare files, or
/// fetches files only when they are needed. A filter that the person or their computer chose runs in
/// every repository anyway.
fn is_closed(folder: &Path) -> bool {
    let wanted = r"^(filter\..*\.(clean|smudge|process)|lfs\.extension\..*|extensions\.partialclone|remote\..*\.(promisor|partialclonefilter))$";
    let Some((code, out, _)) = git(folder, &["config", "--show-scope", "--name-only", "-z", "--get-regexp", wanted]) else {
        return true;
    };
    // 1: there is none of them.
    if code != Some(0) {
        return code != Some(1);
    }
    let said = String::from_utf8_lossy(&out);
    let mut parts = said.split('\0');
    while let (Some(scope), Some(name)) = (parts.next(), parts.next()) {
        if !(name.starts_with("filter.") || name.starts_with("lfs.")) || !matches!(scope, "global" | "system") {
            return true;
        }
    }
    false
}

fn checkout(folder: PathBuf, branch: Option<String>) -> Checkout {
    let base = base(&folder);
    let closed = is_closed(&folder);
    let (mut files, mut more, mut failed) = (Vec::new(), 0, false);
    if !closed {
        let changed = ["diff", "--numstat", "-z", "-M", NO_EXTERNAL, NO_TEXTCONV, SUBMODULES, &base, "--"];
        let compared = said(&folder, &changed);
        let unknown = said(&folder, &["ls-files", "--others", "--exclude-standard", "-z"]);
        failed = compared.is_none() || unknown.is_none();
        files = compared.map(|said| numstat(&said)).unwrap_or_default();
        let unknown = unknown.unwrap_or_default();
        // A repository or a checkout inside is named as a folder; it is not a file of this one.
        let unknown = unknown.split('\0').filter(|path| !path.is_empty() && !path.ends_with('/'));
        files.extend(unknown.map(|path| File { path: path.to_owned(), from: None, added: None, removed: None, new: true }));
        files.sort_by(|a, b| a.path.cmp(&b.path));
        more = files.len().saturating_sub(MOST_FILES);
        files.truncate(MOST_FILES);
        for file in files.iter_mut().filter(|file| file.new).take(COUNTED) {
            file.added = text_of(&folder.join(&file.path)).ok().map(|text| all_new(&text).len() as u32);
            file.removed = file.added.map(|_| 0);
        }
    }
    Checkout { folder, branch, base, files, more, closed, failed }
}

/// `work` for each of them at once: git mostly waits for the disk.
fn at_once<T: Send, R: Send>(of: Vec<T>, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let (mut rest, mut out) = (of.into_iter().peekable(), Vec::new());
    while rest.peek().is_some() {
        std::thread::scope(|scope| {
            let work = &work;
            let started: Vec<_> = rest.by_ref().take(AT_ONCE).map(|one| scope.spawn(move || work(one))).collect();
            out.extend(started.into_iter().filter_map(|thread| thread.join().ok()));
        });
    }
    out
}

/// Whether there is a `git` to ask.
pub fn is_there() -> bool {
    said(Path::new("."), &["--version"]).is_some()
}

/// The same folder however it was written, so that two can be compared.
fn whole_name(folder: &Path) -> PathBuf {
    folder.canonicalize().unwrap_or_else(|_| folder.to_owned())
}

/// So many repositories directly in a folder that is none itself are looked at.
const MOST_WITHIN: usize = 40;

/// Whether this folder is in a repository.
pub fn is_in_one(folder: &Path) -> bool {
    folder.ancestors().any(|folder| folder.join(".git").exists())
}

/// A folder that only holds projects stands for those that lie directly in it.
fn projects_in(folder: &Path) -> Vec<PathBuf> {
    if is_in_one(folder) {
        return vec![folder.to_owned()];
    }
    let below = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let mut found: Vec<PathBuf> = below.filter(|below| below.join(".git").exists()).collect();
    found.sort();
    found.truncate(MOST_WITHIN);
    found
}

/// The repositories that have changes. Of those of `whole`, every checkout that has some; of those
/// that only `parts` lead to, the checkouts in which these folders lie, for the rest is other work.
pub fn look(whole: &[PathBuf], parts: &[PathBuf]) -> Vec<Repo> {
    let whole: Vec<PathBuf> = whole.iter().flat_map(|folder| projects_in(folder)).collect();
    let all: Vec<(&PathBuf, bool)> = whole.iter().map(|f| (f, true)).chain(parts.iter().map(|f| (f, false))).collect();
    let listed = at_once(all, |(folder, whole)| {
        let trees = trees(&said(folder, &["worktree", "list", "--porcelain"])?);
        // The deepest one that holds the folder: a checkout can lie inside another.
        let folder = whole_name(folder);
        let at = trees.iter().filter(|tree| folder.starts_with(whole_name(&tree.folder)));
        let here = at.max_by_key(|tree| tree.folder.components().count()).map(|tree| tree.folder.clone());
        Some((trees, here, whole))
    });
    let mut repos: Vec<(PathBuf, Vec<Tree>, bool, Vec<PathBuf>)> = Vec::new();
    for (trees, here, whole) in listed.into_iter().flatten() {
        let Some(first) = trees.first().map(|tree| tree.folder.clone()) else { continue };
        let at = repos.iter().position(|repo| repo.0 == first).unwrap_or_else(|| {
            repos.push((first, trees, false, Vec::new()));
            repos.len() - 1
        });
        repos[at].2 |= whole;
        repos[at].3.extend(here);
    }
    let read = at_once(repos, |(folder, all, whole, here)| {
        let there = all.into_iter().filter(|tree| tree.folder.is_dir() && (whole || here.contains(&tree.folder))).collect();
        let checkouts = at_once(there, |tree: Tree| checkout(tree.folder, tree.branch));
        let checkouts = checkouts.into_iter().filter(|one| one.closed || one.failed || !one.files.is_empty()).collect();
        Repo { folder, checkouts }
    });
    read.into_iter().filter(|repo| !repo.checkouts.is_empty()).collect()
}

fn text_of(file: &Path) -> Result<String, Diff> {
    // A link is not followed: it may lead anywhere.
    let meta = std::fs::symlink_metadata(file).map_err(|_| Diff::Failed)?;
    if !meta.is_file() {
        return Err(Diff::NotText);
    }
    if meta.len() > LARGEST {
        return Err(Diff::TooLarge);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file).and_then(|mut file| file.read_to_end(&mut bytes)).map_err(|_| Diff::Failed)?;
    if bytes.contains(&0) {
        return Err(Diff::NotText);
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The changes of one file of a checkout.
pub fn diff(folder: &Path, base: &str, file: &File) -> Diff {
    if file.new {
        return match text_of(&folder.join(&file.path)) {
            Ok(text) => Diff::Rows(all_new(&text)),
            Err(why) => why,
        };
    }
    if file.added.is_none() {
        return Diff::NotText;
    }
    let mut words = vec!["diff", "--no-color", NO_EXTERNAL, NO_TEXTCONV, SUBMODULES, "-M", "-U3", base, "--"];
    words.extend(file.from.as_deref());
    words.push(&file.path);
    match git(folder, &words) {
        Some((_, _, true)) => Diff::TooLarge,
        Some((Some(0), out, false)) => Diff::Rows(rows(&String::from_utf8_lossy(&out))),
        _ => Diff::Failed,
    }
}
