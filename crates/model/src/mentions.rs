//! The files of a project that come up after an `@` in a chat (`session-23`, F-2).
use crate::search::fold;
use crate::writing::Written;

/// More rows than these are for writing on.
const MOST: usize = 40;

/// Where the word begins that names a file, and what of it was written.
pub fn begun(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let before = text.get(..cursor)?;
    let at = before.rfind('@')?;
    let typed = &before[at + 1..];
    // An address of a person is none.
    let alone = before[..at].chars().next_back().is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '"'));
    (alone && !typed.contains(char::is_whitespace)).then_some((at, typed))
}

/// Those whose name begins so, then those that have it in their name, then in their path. The
/// shorter ones first: they are nearer.
pub fn find<'a>(files: &'a [String], typed: &str) -> Vec<&'a str> {
    let typed = fold(typed);
    let rank = |path: &str| {
        let path = fold(path);
        let name = path.rsplit('/').next().unwrap_or_default();
        match (name.starts_with(&typed), name.contains(&typed), path.contains(&typed)) {
            (true, ..) => Some(0),
            (_, true, _) => Some(1),
            (.., true) => Some(2),
            _ => None,
        }
    };
    let fits = files.iter().filter_map(|path| Some((rank(path)?, path.matches('/').count(), path.as_str())));
    let mut fits: Vec<_> = fits.collect();
    fits.sort();
    fits.into_iter().take(MOST).map(|(.., path)| path).collect()
}

/// The text with the file in the place of what was written of it.
pub fn named(text: &str, at: usize, cursor: usize, path: &str) -> Written {
    let word = if path.contains(' ') { format!("@\"{path}\" ") } else { format!("@{path} ") };
    let after = text[cursor..].strip_prefix(' ').unwrap_or(&text[cursor..]);
    Written { cursor: at + word.len(), text: [&text[..at], &word, after].concat() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_named_after_its_sign() {
        assert_eq!(begun("bak @src/İş", 13), Some((4, "src/İş")));
        assert_eq!(begun("@", 1), Some((0, "")));
        for (text, cursor) in [("elif@example.com", 16), ("@a b", 4), ("none", 4), ("@ş", 2)] {
            assert_eq!(begun(text, cursor), None, "{text}");
        }
        let now = named("bak @re şimdi", 4, 7, "README.md");
        assert_eq!((now.text.as_str(), now.cursor), ("bak @README.md şimdi", 15));
        assert_eq!(named("@", 0, 1, "a b.txt").text, "@\"a b.txt\" ");
    }

    #[test]
    fn the_nearest_name_comes_first() {
        let files = ["docs/main.md", "src/main.rs", "src/ui/domain.rs", "main/other.rs", "IŞIK.md", "main.rs"];
        let files = files.map(str::to_owned);
        assert_eq!(find(&files, "main"), ["main.rs", "docs/main.md", "src/main.rs", "src/ui/domain.rs", "main/other.rs"]);
        assert_eq!(find(&files, "ışık"), ["IŞIK.md"]);
        assert_eq!(find(&files, "").len(), files.len());
    }
}
