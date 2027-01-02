//! Files that Weavr makes of what somebody pastes for an agent (`session-18`): pictures, and keys that
//! are not to stand in a conversation. They are this person's alone and go by themselves.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long a key stays (K-4), and a picture (P-5).
const KEYS: Duration = Duration::from_secs(24 * 60 * 60);
const PICTURES: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// How often it is looked whether something is that old.
pub const SWEPT_EVERY: Duration = Duration::from_secs(60 * 60);
/// What a picture may have; agents take no larger ones.
pub const LARGEST: usize = 20 << 20;
const ENDS: [&str; 4] = ["png", "jpg", "gif", "webp"];

#[derive(Debug, Clone)]
pub struct Given(PathBuf);

impl Given {
    /// Beside the settings.
    pub fn beside(settings: &Path) -> Given {
        let name = settings.file_stem().unwrap_or_default().to_string_lossy();
        Given(settings.with_file_name(format!("{name}-given")))
    }

    pub fn key(&self, key: &str) -> std::io::Result<PathBuf> {
        self.write("key", "txt", key.as_bytes())
    }

    /// `end`: one of [`ENDS`].
    pub fn picture(&self, end: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        self.write("picture", end, bytes)
    }

    /// A copy of a picture that somebody chose, for the next message. `None`: it is none that agents
    /// read. Otherwise the key of why there is no copy.
    pub fn copy_of(&self, file: &Path) -> Option<Result<PathBuf, &'static str>> {
        let end = file.extension()?.to_str()?.to_lowercase();
        let end = if end == "jpeg" { "jpg" } else { &end };
        if !ENDS.contains(&end) {
            return None;
        }
        let long = std::fs::metadata(file).map_or(0, |m| m.len());
        if long > LARGEST as u64 {
            return Some(Err("picture.too_large"));
        }
        let copy = std::fs::read(file).and_then(|bytes| self.picture(end, &bytes));
        Some(copy.map_err(|_| "picture.not_kept"))
    }

    fn write(&self, kind: &str, end: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        std::fs::create_dir_all(&self.0)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let file = self.0.join(format!("{kind}-{now:x}-{:x}{count:x}.{end}", std::process::id()));
        let mut new = std::fs::OpenOptions::new();
        new.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut new, 0o600);
        std::io::Write::write_all(&mut new.open(&file)?, bytes)?;
        Ok(file)
    }

    /// Takes away what is old. Only files that were made here.
    pub fn sweep(&self, now: SystemTime) {
        for file in std::fs::read_dir(&self.0).into_iter().flatten().flatten() {
            let name = file.file_name();
            let stays = match name.to_str() {
                Some(name) if name.starts_with("key-") && name.ends_with(".txt") => KEYS,
                Some(name) if name.starts_with("picture-") => PICTURES,
                _ => continue,
            };
            let written = file.metadata().and_then(|m| m.modified());
            if written.is_ok_and(|at| now.duration_since(at).is_ok_and(|old| old > stays)) {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }

    /// What was said, without the lines that only name a picture of this folder, and those pictures.
    /// Nothing else that a conversation names is opened.
    pub fn pictures_in<'a>(&self, text: &'a str) -> (String, Vec<&'a Path>) {
        let (mut words, mut pictures) = (Vec::new(), Vec::new());
        for line in text.lines() {
            let path = Path::new(line.trim());
            let ours = path.parent() == Some(&self.0)
                && path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("picture-"))
                && path.extension().and_then(|e| e.to_str()).is_some_and(|e| ENDS.contains(&e));
            match ours {
                true => pictures.push(path),
                false => words.push(line),
            }
        }
        (words.join("\n").trim_end().to_owned(), pictures)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn folder(name: &str) -> (Given, PathBuf) {
        let dir = std::env::temp_dir().join(format!("weavr-given-{name}-{}", std::process::id()));
        (Given::beside(&dir.join("app.json")), dir)
    }

    #[test]
    fn what_is_old_goes_and_a_foreign_file_stays() {
        let (given, dir) = folder("old");
        let key = given.key("ş").unwrap();
        let picture = given.picture("png", b"x").unwrap();
        assert_ne!(key, given.key("ş").unwrap(), "each has a file of its own");
        let foreign = key.with_file_name("notes.txt");
        std::fs::write(&foreign, "").unwrap();
        given.sweep(SystemTime::now());
        assert!(key.exists() && picture.exists());
        given.sweep(SystemTime::now() + KEYS + Duration::from_secs(60));
        assert!(!key.exists() && picture.exists());
        given.sweep(SystemTime::now() + PICTURES + Duration::from_secs(60));
        assert!(!picture.exists() && foreign.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_pictures_of_this_folder_are_shown() {
        let (given, _) = folder("shown");
        let own = given.0.join("picture-1-2.png").display().to_string();
        let text = format!("Bu ne?\n{own}\nC:\\başka\\picture-1.png\n{}", given.0.join("key-1.txt").display());
        let (words, pictures) = given.pictures_in(&text);
        assert_eq!(pictures, [Path::new(&own)]);
        assert!(words.starts_with("Bu ne?\nC:") && words.contains("key-1"));
        let beyond = given.0.join("..").join("picture-1.png").display().to_string();
        assert!(given.pictures_in(&beyond).1.is_empty());
    }
}
