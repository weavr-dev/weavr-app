//! Keys and passwords in a text that somebody pastes (`session-18`). It may miss one; what it names
//! should be one.
use std::ops::Range;

/// How the keys of well-known services begin, and how long one is at least. In two parts, so that no
/// tool that looks for keys takes this list for one.
const BEGINS: [(&str, &str, usize); 17] = [
    ("sk", "-", 24),
    ("sk_", "live_", 20),
    ("rk_", "live_", 20),
    ("gh", "p_", 30),
    ("gh", "o_", 30),
    ("gh", "u_", 30),
    ("gh", "s_", 30),
    ("github", "_pat_", 40),
    ("gl", "pat-", 20),
    ("xox", "b-", 24),
    ("xox", "p-", 24),
    ("xox", "e-", 24),
    ("AK", "IA", 20),
    ("AI", "za", 35),
    ("ya", "29.", 30),
    ("np", "m_", 30),
    ("hf", "_", 30),
];
/// Parts of the names that such values have, as in the line of a settings file.
const NAMED: [&str; 11] =
    ["password", "passwd", "secret", "token", "apikey", "api_key", "private_key", "şifre", "sifre", "parola", "anahtar"];
/// A value behind such a name is at least so long, and has so many different signs.
const LEAST: usize = 12;
const DIFFERENT: usize = 8;

/// Where they stand, in their order and none over another.
pub fn keys_in(text: &str) -> Vec<Range<usize>> {
    let mut found = blocks(text);
    for word in words(text) {
        if !found.iter().any(|one| one.start < word.end && word.start < one.end) && is_key(text, &word) {
            found.push(word);
        }
    }
    found.sort_by_key(|one| one.start);
    found
}

/// The text with each of them changed for what `instead` says.
pub fn without_keys(text: &str, mut instead: impl FnMut(&str) -> Option<String>) -> Option<String> {
    let (mut out, mut from) = (String::with_capacity(text.len()), 0);
    for key in keys_in(text) {
        out.push_str(&text[from..key.start]);
        out.push_str(&instead(&text[key.clone()])?);
        from = key.end;
    }
    out.push_str(&text[from..]);
    Some(out)
}

/// Whole private keys, from their first line to their last.
fn blocks(text: &str) -> Vec<Range<usize>> {
    let (mut found, mut from) = (Vec::new(), 0);
    while let Some(at) = text[from..].find("-----BEGIN ").map(|at| at + from) {
        let head = text[at..].lines().next().unwrap_or_default();
        from = at + head.len();
        if !head.contains("PRIVATE") {
            continue;
        }
        let end = text[from..].find("-----END ").map(|end| end + from);
        let end = end.map_or(text.len(), |end| end + text[end..].lines().next().unwrap_or_default().trim_end().len());
        found.push(at..end);
        from = end;
    }
    found
}

fn words(text: &str) -> Vec<Range<usize>> {
    let ends = |c: char| c.is_whitespace() || "\"'`=:,;()<>[]{}|&".contains(c);
    let (mut found, mut from) = (Vec::new(), None);
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (from, ends(c)) {
            (None, false) => from = Some(at),
            (Some(start), true) => {
                // The dot of a sentence is none of it.
                found.push(start..start + text[start..at].trim_end_matches('.').len());
                from = None;
            }
            _ => {}
        }
    }
    found
}

fn is_key(text: &str, at: &Range<usize>) -> bool {
    let word = &text[at.clone()];
    let plain = word.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let begins = |(one, two, least): &(&str, &str, usize)| {
        let rest = word.strip_prefix(one).and_then(|rest| rest.strip_prefix(two));
        word.len() >= *least && rest.is_some_and(varied)
    };
    // Three parts, of which the first is always `{"` in base64.
    let signed = word.starts_with("eyJ") && word.len() >= 40 && word.split('.').count() == 3;
    plain && (BEGINS.iter().any(begins) || signed) || is_named(text, at)
}

/// Whether it is the value of something that is called a password or a key.
fn is_named(text: &str, at: &Range<usize>) -> bool {
    let before = text[..at.start].trim_end_matches([' ', '"', '\'', '`']);
    let Some(before) = before.strip_suffix(['=', ':']) else { return false };
    let name = before.trim_end_matches([' ', '"', '\'', '`', ':']);
    let begins = name.rfind(|c: char| !(c.is_alphanumeric() || "-_.".contains(c)));
    let name = &name[begins.map_or(0, |at| at + name[at..].chars().next().map_or(1, char::len_utf8))..];
    let name = name.to_lowercase().replace('-', "_");
    let word = &text[at.clone()];
    // A place, a variable or a word of a sentence is none.
    let other = word.contains(['/', '\\', '$', '%', '*']) || word.contains("...") || word.contains('…');
    word.len() >= LEAST && !other && varied(word) && NAMED.iter().any(|part| name.contains(part))
}

/// Letters and digits in some disorder: no name, and nothing like `xxxxxxxx`.
fn varied(word: &str) -> bool {
    let mut signs: Vec<char> = word.chars().collect();
    let digits = signs.iter().any(char::is_ascii_digit);
    signs.sort_unstable();
    signs.dedup();
    digits && signs.len() >= DIFFERENT
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// Made here, so that no file has one.
    fn made(begins: &str) -> String {
        format!("{begins}{}", "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8s9T0")
    }

    /// `~` for the sign of an assignment and `^` for a colon: written out, a check of this repository
    /// takes the example for a real one.
    fn assigned(text: &str) -> String {
        text.replace('~', "=").replace('^', ":")
    }

    fn found(text: &str) -> Vec<&str> {
        keys_in(text).into_iter().map(|at| &text[at]).collect()
    }

    #[test]
    fn keys_of_services_are_found_wherever_they_stand() {
        for (one, two, _) in BEGINS {
            let key = made(&format!("{one}{two}"));
            for text in [key.clone(), format!("şunu dene: \"{key}\", olur mu?"), format!("KEY={key}\nson")] {
                assert_eq!(found(&text), [key.as_str()], "{text}");
            }
        }
        let signed = format!("{}.{}.{}", made("eyJ"), made("eyJ"), made(""));
        assert_eq!(found(&format!("Bearer {signed}")), [signed.as_str()]);
    }

    #[test]
    fn a_value_is_told_by_its_name() {
        let value = "Kq7vLz19pWx3";
        for text in [
            "DB_PASSWORD~@",
            "client-secret^ '@'",
            "{\"apiKey\"^ \"@\"}",
            "şifre token ~ @ bitti",
            "veritabanı şifresi^ @",
            "PAROLA~@",
        ] {
            let text = assigned(text).replace('@', value);
            assert_eq!(found(&text), [value], "{text}");
        }
    }

    #[test]
    fn a_private_key_is_one_piece() {
        let block = format!("-----BEGIN RSA {} KEY-----\nabc\ndef\n-----END RSA {0} KEY-----", "PRIVATE");
        assert_eq!(found(&format!("önce\n{block}\nsonra")), [block.as_str()]);
        assert!(found("-----BEGIN CERTIFICATE-----\nabc\n-----END CERTIFICATE-----").is_empty());
    }

    #[test]
    fn what_only_looks_like_it_is_left_alone() {
        let hash = "5f2b1699a35220afee05db15539da920c828185d";
        for text in [
            hash,
            "password^ change-me-later",
            "the token expires after 1234567890 seconds",
            "API_KEY~$MY_KEY_1234567",
            "SECRET_FILE=C:\\keys\\prod1\\db.txt",
            "sk-…",
            "token~xxxxxxxxxxxxxxx1",
            "https://example.com/?q=a1b2c3d4e5f6",
            "01a2d0bc-f1b6-74f2-a9ff-e94f59176d35",
        ] {
            let text = assigned(text);
            assert!(found(&text).is_empty(), "{text}: {:?}", found(&text));
        }
    }

    #[test]
    fn each_is_changed_and_the_rest_stays() {
        let (one, two) = (made("gho_"), made("hf_"));
        let mut count = 0;
        let text = without_keys(&format!("ğ {one} ve {two}."), |_| {
            count += 1;
            Some(format!("<{count}>"))
        });
        assert_eq!(text.as_deref(), Some("ğ <1> ve <2>."));
        assert_eq!(without_keys(&one, |_| None), None, "it could not be put away");
    }
}
