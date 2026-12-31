//! What a copy of a project has that its main line has not: what `git` says, read into files and into
//! the rows of one file, one below the other or side by side.
use std::ops::Range;
use std::path::PathBuf;

use crate::text::printable;

/// A tab is as wide as this.
const TAB: &str = "    ";
/// So much of a line is drawn: a file in one line would otherwise hold the window up.
const LONGEST: usize = 2000;
/// Lines with more words than this are not compared word by word.
const MOST_WORDS: usize = 400;

/// One checkout of a repository (`git worktree`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    pub folder: PathBuf,
    pub branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: String,
    /// What it was called before it was renamed.
    pub from: Option<String>,
    /// `None` for a file that is not text.
    pub added: Option<u32>,
    pub removed: Option<u32>,
    /// Git does not know it yet.
    pub new: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    /// Its number before and after.
    pub old: Option<u32>,
    pub new: Option<u32>,
    /// As it is in the file, for copying.
    pub raw: String,
    /// As it is drawn.
    pub text: String,
    /// The words of it that are others than in the line it stands for, in bytes of `text`.
    pub marks: Vec<Range<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// So many lines that are the same are left out.
    Gap(u32),
    Line(Line),
}

/// What is drawn in one row of the window, by the places of the lines among the [`Row`]s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Gap(u32),
    One(usize),
    Two(Option<usize>, Option<usize>),
}

/// `git worktree list --porcelain`.
pub fn trees(said: &str) -> Vec<Tree> {
    said.split("\n\n")
        .filter(|block| !block.lines().any(|line| line == "bare" || line.starts_with("prunable")))
        .filter_map(|block| {
            let mut lines = block.lines();
            let folder = PathBuf::from(lines.next()?.strip_prefix("worktree ")?);
            let branch = lines.find_map(|line| line.strip_prefix("branch refs/heads/")).map(str::to_owned);
            Some(Tree { folder, branch })
        })
        .collect()
}

/// `git diff --numstat -z`.
pub fn numstat(said: &str) -> Vec<File> {
    let mut parts = said.split('\0');
    let mut out = Vec::new();
    while let Some(head) = parts.next() {
        let mut fields = head.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) = (fields.next(), fields.next(), fields.next()) else { continue };
        // A renamed file has its two names behind the counts.
        let (from, path) = match path {
            "" => (parts.next().map(str::to_owned), parts.next().unwrap_or_default()),
            path => (None, path),
        };
        out.push(File { path: path.to_owned(), from, added: added.parse().ok(), removed: removed.parse().ok(), new: false });
    }
    out
}

fn line(kind: Kind, old: Option<u32>, new: Option<u32>, raw: &str) -> Line {
    let raw = raw.strip_suffix('\r').unwrap_or(raw);
    let mut text = printable(&raw.chars().take(LONGEST).collect::<String>()).replace('\t', TAB);
    if raw.chars().nth(LONGEST).is_some() {
        text.push('…');
    }
    Line { kind, old, new, raw: raw.to_owned(), text, marks: Vec::new() }
}

/// The patch of one file as `git diff` writes it.
pub fn rows(patch: &str) -> Vec<Row> {
    let mut out = Vec::new();
    let (mut old, mut new, mut inside) = (1, 1, false);
    for said in patch.split('\n') {
        if let Some((from, to)) = hunk(said) {
            // Between two hunks, and before the first one, nothing changed.
            if to > new {
                out.push(Row::Gap(to - new));
            }
            (old, new, inside) = (from, to, true);
            continue;
        }
        if !inside {
            continue;
        }
        let mut letters = said.chars();
        match letters.next() {
            Some(' ') => {
                out.push(Row::Line(line(Kind::Same, Some(old), Some(new), letters.as_str())));
                (old, new) = (old + 1, new + 1);
            }
            Some('+') => {
                out.push(Row::Line(line(Kind::Added, None, Some(new), letters.as_str())));
                new += 1;
            }
            Some('-') => {
                out.push(Row::Line(line(Kind::Removed, Some(old), None, letters.as_str())));
                old += 1;
            }
            // "No newline at end of file".
            Some('\\') => {}
            _ => inside = false,
        }
    }
    mark(&mut out);
    out
}

/// The first line numbers of `@@ -12,4 +12,6 @@`.
fn hunk(said: &str) -> Option<(u32, u32)> {
    let mut parts = said.strip_prefix("@@ -")?.split(' ');
    let number = |part: &str| -> Option<(u32, u32)> {
        let mut two = part.split(',');
        Some((two.next()?.parse().ok()?, two.next().map_or(Some(1), |n| n.parse().ok())?))
    };
    let (old, gone) = number(parts.next()?)?;
    let (new, came) = number(parts.next()?.strip_prefix('+')?)?;
    // A side with no lines names the line before.
    Some((old + u32::from(gone == 0), new + u32::from(came == 0)))
}

/// A file that git does not know yet: all of it is new.
pub fn all_new(text: &str) -> Vec<Row> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    if text.is_empty() {
        return Vec::new();
    }
    let lines = text.split('\n').zip(1..);
    lines.map(|(raw, at)| Row::Line(line(Kind::Added, None, Some(at), raw))).collect()
}

/// The lines that were removed and those that came in their place, by their places.
fn changes(rows: &[Row]) -> impl Iterator<Item = (Range<usize>, Range<usize>)> + '_ {
    let is = |at: usize, kind: Kind| matches!(rows.get(at), Some(Row::Line(line)) if line.kind == kind);
    let mut at = 0;
    std::iter::from_fn(move || {
        while at < rows.len() && !is(at, Kind::Removed) && !is(at, Kind::Added) {
            at += 1;
        }
        let from = at;
        while is(at, Kind::Removed) {
            at += 1;
        }
        let between = at;
        while is(at, Kind::Added) {
            at += 1;
        }
        (at > from).then_some((from..between, between..at))
    })
}

fn mark(rows: &mut [Row]) {
    let pairs: Vec<_> = changes(rows).flat_map(|(gone, came)| gone.zip(came)).collect();
    for (a, b) in pairs {
        let (Some(Row::Line(before)), Some(Row::Line(after))) = (rows.get(a), rows.get(b)) else { continue };
        let (gone, came) = differing(&before.text, &after.text);
        for (at, marks) in [(a, gone), (b, came)] {
            if let Some(Row::Line(line)) = rows.get_mut(at) {
                line.marks = marks;
            }
        }
    }
}

/// Words, runs of blanks and single signs.
fn words(text: &str) -> Vec<Range<usize>> {
    let kind = |c: char| {
        if c.is_alphanumeric() || c == '_' {
            1
        } else if c.is_whitespace() {
            2
        } else {
            0
        }
    };
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut last = 0;
    for (at, c) in text.char_indices() {
        let now = kind(c);
        match out.last_mut() {
            Some(word) if now != 0 && now == last => word.end = at + c.len_utf8(),
            _ => out.push(at..at + c.len_utf8()),
        }
        last = now;
    }
    out
}

/// What of each of two lines is not in the other, in order. Nothing for lines with hardly anything
/// in common: all of them is different, which their ground says.
fn differing(a: &str, b: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let (x, y) = (words(a), words(b));
    if x.len() > MOST_WORDS || y.len() > MOST_WORDS {
        return (Vec::new(), Vec::new());
    }
    // The longest run of words that both have, in this order.
    let mut long = vec![0u16; (x.len() + 1) * (y.len() + 1)];
    let at = |i: usize, j: usize| i * (y.len() + 1) + j;
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            long[at(i, j)] = if a[x[i].clone()] == b[y[j].clone()] {
                long[at(i + 1, j + 1)] + 1
            } else {
                long[at(i + 1, j)].max(long[at(i, j + 1)])
            };
        }
    }
    let (mut i, mut j, mut shared) = (0, 0, 0);
    let (mut gone, mut came): (Vec<Range<usize>>, Vec<Range<usize>>) = Default::default();
    let take = |marks: &mut Vec<Range<usize>>, word: &Range<usize>| match marks.last_mut() {
        Some(last) if last.end == word.start => last.end = word.end,
        _ => marks.push(word.clone()),
    };
    while i < x.len() || j < y.len() {
        if i < x.len() && j < y.len() && a[x[i].clone()] == b[y[j].clone()] {
            shared += a[x[i].clone()].trim().len();
            (i, j) = (i + 1, j + 1);
        } else if j >= y.len() || i < x.len() && long[at(i + 1, j)] >= long[at(i, j + 1)] {
            take(&mut gone, &x[i]);
            i += 1;
        } else {
            take(&mut came, &y[j]);
            j += 1;
        }
    }
    let solid = |text: &str| text.split_whitespace().map(str::len).sum::<usize>();
    if shared * 3 < solid(a).max(solid(b)) {
        return (Vec::new(), Vec::new());
    }
    (gone, came)
}

/// One below the other.
pub fn unified(rows: &[Row]) -> Vec<Shown> {
    rows.iter()
        .enumerate()
        .map(|(at, row)| match row {
            Row::Gap(n) => Shown::Gap(*n),
            Row::Line(_) => Shown::One(at),
        })
        .collect()
}

/// Side by side: a line that came stands beside the one that went.
pub fn split(rows: &[Row]) -> Vec<Shown> {
    let mut changes = changes(rows).peekable();
    let mut out = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        if let Some((gone, came)) = changes.next_if(|(gone, _)| gone.start == at) {
            let long = gone.len().max(came.len());
            at = came.end;
            out.extend((0..long).map(|n| {
                Shown::Two(Some(gone.start + n).filter(|i| *i < gone.end), Some(came.start + n).filter(|i| *i < came.end))
            }));
            continue;
        }
        out.push(match &rows[at] {
            Row::Gap(n) => Shown::Gap(*n),
            Row::Line(_) => Shown::Two(Some(at), Some(at)),
        });
        at += 1;
    }
    out
}
