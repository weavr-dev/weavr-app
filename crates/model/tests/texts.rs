use std::collections::BTreeSet;
use weavr_app_model::keymap::TABLE;
use weavr_app_model::text::{Lang, Texts};

fn places(text: &str) -> BTreeSet<String> {
    text.split('{').skip(1).filter_map(|r| r.split_once('}').map(|(n, _)| n.to_owned())).collect()
}

#[test]
fn both_languages_have_the_same_texts() {
    let (en, tr) = (Texts::new(Lang::En), Texts::new(Lang::Tr));
    let keys = |t: &Texts| t.keys().map(str::to_owned).collect::<BTreeSet<_>>();
    assert_eq!(keys(&en), keys(&tr));
    for key in keys(&en) {
        assert!(!en.get(&key).trim().is_empty() && !tr.get(&key).trim().is_empty(), "{key}");
        assert_eq!(places(&en.get(&key)), places(&tr.get(&key)), "{key}");
    }
}

#[test]
fn every_command_has_a_text() {
    let en = Texts::new(Lang::En);
    for entry in TABLE {
        assert!(en.has(entry.text), "{}", entry.text);
    }
}

#[test]
fn the_screen_says_terminal_and_never_session() {
    let (en, tr) = (Texts::new(Lang::En), Texts::new(Lang::Tr));
    for key in en.keys() {
        assert!(!en.get(key).to_lowercase().contains("session"), "{key}");
        // To log in is "oturum açmak", also in the warning that the terminal interface has as well, and
        // so is to sign in to the computer.
        let logs_in = ["account.", "sign_in."].iter().any(|of| key.starts_with(of));
        let logs_in = logs_in || ["share.warns_type", "words.terminals"].contains(&key);
        assert!(!tr.get(key).to_lowercase().contains("oturum") || logs_in, "{key}");
    }
}

/// The word of the terminal interface and of the site.
#[test]
fn a_team_has_one_word_in_turkish() {
    let tr = Texts::new(Lang::Tr);
    let other: Vec<_> = tr.keys().filter(|k| tr.get(k).to_lowercase().contains("takım")).collect();
    assert!(other.is_empty(), "{other:?}");
}

/// The word of the terminal interface for a folder with its tabs. The words only typed to find a
/// command (`words.`) still know the one the app used before. The question about the daily count
/// speaks of what people work on, and its words are those of `count-1`.
#[test]
fn a_folder_with_its_tabs_is_a_workspace() {
    for (lang, other) in [(Lang::En, "project"), (Lang::Tr, "proje")] {
        let texts = Texts::new(lang);
        let shown = texts.keys().filter(|k| !k.starts_with("words.") && *k != "count.question");
        // What stands in `{places}` is a name in the code; nobody reads it.
        let blank = |k: &str| texts.with(k, &places(&texts.get(k)).iter().map(|p| (p.as_str(), "")).collect::<Vec<_>>());
        let wrong: Vec<_> = shown.filter(|k| blank(k).to_lowercase().contains(other)).collect();
        assert!(wrong.is_empty(), "{lang:?}: {wrong:?}");
    }
}

#[test]
fn values_are_put_in() {
    let en = Texts::new(Lang::En);
    assert_eq!(en.with("tree.minutes", &[("n", "4")]), "4 min");
    assert_eq!(en.get("no.such.text"), "no.such.text");
}

#[test]
fn a_language_is_found_from_what_windows_says() {
    assert_eq!(Lang::from_system("tr-TR"), Lang::Tr);
    assert_eq!(Lang::from_system("en-GB"), Lang::En);
    assert_eq!(Lang::from_system("de-DE"), Lang::En);
    assert_eq!(Lang::from_system(""), Lang::En);
}

/// Names as Windows and as other systems write them.
#[test]
fn a_language_is_found_however_it_is_written() {
    for turkish in ["tr", "TR", "tr-CY", "tr_TR.UTF-8"] {
        assert_eq!(Lang::from_system(turkish), Lang::Tr, "{turkish}");
    }
    for other in ["C", "POSIX", "en-TR", "ku_TR.UTF-8"] {
        assert_eq!(Lang::from_system(other), Lang::En, "{other}");
    }
}

/// Texts asked for in the code exist, and no text is left over.
#[test]
fn the_code_and_the_catalog_agree() {
    let mut code = String::new();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut dirs = vec![root.join("src"), root.join("crates/model/src")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                code.push_str(&std::fs::read_to_string(path).unwrap_or_default());
            }
        }
    }
    let en = Texts::new(Lang::En);
    let known: BTreeSet<&str> = en.keys().collect();
    let groups: BTreeSet<&str> = known.iter().filter_map(|k| k.split('.').next()).collect();
    let asked: BTreeSet<&str> = code
        .split('"')
        .filter(|s| s.split_once('.').is_some_and(|(g, rest)| groups.contains(g) && !rest.is_empty()))
        .filter(|s| !s.ends_with(".exe") && !s.ends_with(".json"))
        .filter(|s| s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.'))
        .collect();
    let missing: Vec<_> = asked.difference(&known).collect();
    assert!(missing.is_empty(), "not in the catalog: {missing:?}");
    // Those of a Mac are found by the name of the usual one.
    let shown = |key: &str| asked.contains(key.strip_suffix("_mac").unwrap_or(key));
    let unused: Vec<_> = known.iter().filter(|key| !shown(key)).collect();
    assert!(unused.is_empty(), "never shown: {unused:?}");
}

/// `update-4`: a text that names Windows has another one for a Mac, under its name with `_mac`.
#[test]
fn on_a_mac_no_text_speaks_of_windows() {
    for lang in [Lang::En, Lang::Tr] {
        let (mac, windows) = (Texts::on(lang, true), Texts::on(lang, false));
        let wrong: Vec<_> = mac.keys().filter(|k| mac.get(k).contains("Windows") || mac.get(k).contains("Ctrl+click")).collect();
        assert!(wrong.is_empty(), "{lang:?}: {wrong:?}");
        assert!(windows.get("about.version").contains("Windows"));
        assert!(mac.with("about.version", &[("version", "1.0.0")]).contains("Mac"));
    }
}
