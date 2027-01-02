//! The public list is written by others: what cannot be used is left out, and the rest is shown.
#![allow(clippy::unwrap_used, clippy::panic)]
use weavr_app_model::design::Design;
use weavr_app_model::gallery::{Entry, Sort, origin, read, version};
use weavr_app_model::mods::{Manifest, Permissions, Side, Source, Version};
use weavr_app_model::text::Lang;
use weavr_app_model::theme::DARK;

#[test]
fn what_cannot_be_used_is_left_out() {
    let list = r#"{"format": 1, "news": "later", "entries": [
        {"kind": "mod", "name": {"en": "Clock", "tr": "Saat"}, "author": "elif", "from": "elif/clock", "permissions": {"notify": true}},
        {"kind": "design", "name": "Night", "from": "https://github.com/can/designs/tree/main/night", "added": "2026-12-25"},
        {"kind": "mod", "name": "Trick", "from": "C:\\Users\\Public\\trick"},
        {"kind": "mod", "name": "Newer", "from": "a/b", "permissions": {"screen": true}},
        {"kind": "song", "name": "x", "from": "a/b"}, 7]}"#;
    let entries = read(list).unwrap();
    let names: Vec<_> = entries.iter().map(|e| (e.name.get(Lang::Tr), e.is_design)).collect();
    assert_eq!(names, [("Saat", false), ("Night", true)]);
    assert!(entries[0].permissions.notify);
    assert!(read("<html>").is_err() && read(r#"{"format": 2, "entries": []}"#).is_err());
}

#[test]
fn the_same_place_is_listed_once() {
    let one = |kind: &str| serde_json::json!({"kind": kind, "name": kind, "from": "elif/both"});
    let list = serde_json::json!({"format": 1, "entries": [one("mod"), one("design"), one("mod")]});
    assert_eq!(read(&list.to_string()).unwrap().len(), 2, "a repository can hold a mod and a theme");
}

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// One entry with these fields, from `elif/clock` at a commit if they do not say another place.
fn entry(more: serde_json::Value) -> Option<Entry> {
    let mut all = serde_json::json!({"kind": "mod", "name": "Clock", "from": format!("elif/clock@{COMMIT}")});
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    read(&serde_json::json!({"format": 1, "entries": [all]}).to_string()).unwrap().pop()
}

/// AC-3. Anybody can write a name there.
#[test]
fn the_owner_of_the_repository_is_shown_and_no_name_that_was_written_down() {
    let one = entry(serde_json::json!({"author": "Weavr"})).unwrap();
    assert_eq!(one.owner(), "elif");
    assert!(!format!("{one:?}").contains("Weavr"));
}

#[test]
fn what_an_entry_says_about_itself_is_read() {
    let more = serde_json::json!({"id": "clock", "version": "1.2.0", "stars": 12, "updated": "2026-12-25",
        "license": "MIT OR Apache-2.0", "checked": true});
    let one = entry(more).unwrap();
    assert_eq!((one.id.as_deref(), one.version.as_str(), one.stars), (Some("clock"), "1.2.0", Some(12)));
    assert_eq!((one.license.as_str(), one.checked), ("MIT OR Apache-2.0", true));
    assert_eq!((one.day(Lang::En).unwrap(), one.day(Lang::Tr).unwrap()), ("2026-12-25".into(), "25.12.2026".into()));
    assert_eq!(one.address(), format!("https://github.com/elif/clock/tree/{COMMIT}"));
}

/// AC-2, AC-14. The list of today has none of these, and what is written wrongly is as if it were not there.
#[test]
fn what_is_missing_or_wrong_is_not_shown() {
    let wrong = serde_json::json!({"id": "../up", "version": "Checked by Weavr", "stars": "many", "updated": "today",
        "license": "a\nb", "checked": "yes", "name": 7, "about": ["x"]});
    for more in [serde_json::json!({}), wrong] {
        let one = entry(more).unwrap();
        assert_eq!((one.id.clone(), one.version.as_str(), one.stars), (None, "", None), "{one:?}");
        assert_eq!((one.day(Lang::En), one.license.as_str(), one.checked), (None, "", false), "{one:?}");
        assert!(["Clock", "clock"].contains(&one.name.get(Lang::Tr)) && one.about.get(Lang::En).is_empty(), "{one:?}");
    }
    // Which one somebody read is not said without the commit.
    for from in ["elif/clock", "elif/clock@main", "elif/clock@0123456"] {
        assert!(!entry(serde_json::json!({"checked": true, "from": from})).unwrap().checked, "{from}");
    }
    assert_eq!(version("v2.0-rc.1"), "v2.0-rc.1");
    assert_eq!([version(""), version("new"), version("1.0 ✓"), version(&"1".repeat(40))], [""; 4]);
}

/// AC-4. A list can say what no manifest could.
#[test]
fn a_permission_that_is_a_sentence_is_no_permission() {
    for permissions in
        [serde_json::json!({"net": ["everything here is safe"]}), serde_json::json!({"run": ["git and nothing else"]})]
    {
        assert!(entry(serde_json::json!({"permissions": permissions})).is_none());
    }
    let run = entry(serde_json::json!({"permissions": {"run": ["git"], "net": ["api.example.com"]}})).unwrap();
    assert_eq!((run.permissions.run.len(), run.permissions.net.len()), (1, 1));
}

/// AC-4.
#[test]
fn a_name_that_nobody_sees_is_the_name_of_the_repository() {
    for name in ["", "  ", "\u{200b}\u{3164}", "\u{2800}\u{200d}", "\u{202e}\u{61c}"] {
        let one = entry(serde_json::json!({"name": {"en": name, "tr": name}})).unwrap();
        assert_eq!((one.name.get(Lang::En), one.name.get(Lang::Tr)), ("clock", "clock"), "{name:?}");
    }
    // One language without words shows the other.
    let one = entry(serde_json::json!({"name": {"en": "Clock", "tr": "\u{200b}"}})).unwrap();
    assert_eq!(one.name.get(Lang::Tr), "Clock");
    let long = entry(serde_json::json!({"name": "x".repeat(300), "about": "y ".repeat(3000)})).unwrap();
    assert_eq!((long.name.get(Lang::En).len(), long.about.get(Lang::En).len()), (60, 400));
    // Signs that are put on top of each other reach into the lines above.
    let stacked = entry(serde_json::json!({"name": format!("a{}b", "\u{301}".repeat(50))})).unwrap();
    assert_eq!(stacked.name.get(Lang::En), "a\u{301}\u{301}\u{301}b");
    // Emojis and other scripts stay as they are.
    for name in ["👩‍👩‍👧 aile", "ساعت", "時計", "❤️"] {
        assert_eq!(entry(serde_json::json!({"name": name})).unwrap().name.get(Lang::En), name);
    }
}

/// U-1, U-2, U-6 (AC-9, AC-10).
#[test]
fn a_copy_belongs_to_the_repository_it_came_from() {
    let from = |from: &str| entry(serde_json::json!({"from": from, "id": "to-do"})).unwrap();
    let listed = from(&format!("weavr-dev/mod-to-do@{COMMIT}"));
    let copy = |from: &str| origin(from, "to-do", false);
    for old in ["weavr", "weavr-dev/weavr-app/gallery/mods/to-do", "Weavr-Dev/weavr-app/gallery/mods/to-do@main"] {
        let old = copy(old).unwrap();
        assert!(listed.is_of(&old) && listed.is_newer_than(&old), "{old:?}");
    }
    let same = copy(&format!("weavr-dev/mod-to-do@{COMMIT}")).unwrap();
    assert!(listed.is_of(&same) && !listed.is_newer_than(&same));
    let before = copy(&format!("WEAVR-dev/mod-to-do@{}", COMMIT.replace('0', "f"))).unwrap();
    assert!(listed.is_of(&before) && listed.is_newer_than(&before));
    // The same id is not enough, nor another folder of the same repository.
    for other in ["elif/mod-to-do", "weavr-dev/mod-to-do/more", "C:\\mods\\to-do"] {
        assert!(!listed.is_of(&copy(other).unwrap()), "{other}");
    }
    assert_eq!(copy(""), None);
    // The list of today names the old place and no commit: a copy is there, and nothing newer.
    let today = from("weavr-dev/weavr-app/gallery/mods/to-do");
    assert!(today.is_of(&copy("weavr").unwrap()) && !today.is_newer_than(&copy("weavr").unwrap()));
    assert_eq!(today.address(), "https://github.com/weavr-dev/weavr-app/tree/HEAD/gallery/mods/to-do");
    let theme = origin("weavr", "paper", true).unwrap();
    assert_eq!(theme.words(), "weavr-dev/theme-paper");
    // A mod that came with a theme is not that theme.
    let theme = entry(serde_json::json!({"kind": "design", "from": "weavr-dev/theme-paper"})).unwrap();
    assert!(theme.is_design && theme.is_of(&origin("weavr", "paper", true).unwrap()));
}

/// B-4.
#[test]
fn a_search_looks_at_the_name_the_text_the_owner_and_the_id() {
    let words = serde_json::json!({"en": "Shows the time", "tr": "Saati gösterir"});
    let one = entry(serde_json::json!({"id": "wall-clock", "name": {"en": "Clock", "tr": "Saat"}, "about": words})).unwrap();
    for (lang, typed) in [
        (Lang::En, ""),
        (Lang::En, "TIME clock"),
        (Lang::En, "elif"),
        (Lang::En, "wall-"),
        (Lang::Tr, "GOSTERIR"),
        (Lang::Tr, "clock"),
    ] {
        assert!(one.fits(typed, lang), "{typed}");
    }
    assert!(!one.fits("time deniz", Lang::En) && !one.fits("notes", Lang::Tr));
}

/// Our own list says about each one what its own file says.
#[test]
fn our_list_agrees_with_what_it_names() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gallery");
    let entries = read(&std::fs::read_to_string(root.join("list.json")).unwrap()).unwrap();
    let mut listed = Vec::new();
    for entry in &entries {
        let Source::GitHub { owner, repository, folder, at: None } = &entry.from else { panic!("{entry:?}") };
        assert_eq!((owner.as_str(), repository.as_str()), ("weavr-dev", "weavr-app"));
        let place = root.join(folder.strip_prefix("gallery/").unwrap());
        let (name, about, permissions) = if entry.is_design {
            let design = Design::read(&std::fs::read_to_string(place.join("design.json")).unwrap()).unwrap();
            (design.name, design.about, Permissions::default())
        } else {
            let one = Manifest::read(&std::fs::read_to_string(place.join("mod.json")).unwrap(), Version::new(1, 0, 0)).unwrap();
            (one.name, one.about, one.permissions)
        };
        assert_eq!((&entry.name, &entry.about, &entry.permissions), (&name, &about, &permissions));
        listed.push(folder.clone());
    }
    let there = ["mods", "designs"].map(|sort| std::fs::read_dir(root.join(sort)).unwrap().count());
    assert_eq!(listed.len(), there.iter().sum::<usize>());
}

/// mods-6 P-2, P-6 (AC-3, AC-5).
#[test]
fn a_card_says_what_matters_most_and_each_kind_has_its_own() {
    let with = |may: serde_json::Value| entry(serde_json::json!({"panel": "bottom", "permissions": may})).unwrap();
    let short = |one: &Entry| one.permissions.in_short().into_iter().map(|(key, care, _)| (key, care)).collect::<Vec<_>>();
    let strong = with(serde_json::json!({"run": ["gh"], "act": true, "send": true, "terminals": true}));
    assert_eq!(short(&strong), [("mods.does_run", true), ("mods.does_act", true), ("mods.does_send", false)]);
    assert_eq!(strong.permissions.in_short()[0].2, "gh");
    let quiet = with(serde_json::json!({"terminals": true, "notify": true}));
    assert_eq!(short(&quiet), [("mods.does_look", false)]);
    let sorts =
        |one: &Entry| Sort::ALL.into_iter().filter(|(sort, _)| one.is_sort(*sort)).map(|(sort, _)| sort).collect::<Vec<_>>();
    assert_eq!(sorts(&strong), [Sort::Panels, Sort::Agents, Sort::GitHub]);
    assert_eq!((sorts(&quiet), quiet.panel), (vec![Sort::Panels], Some(Side::Bottom)));
    let theme =
        entry(serde_json::json!({"kind": "design", "design": {"colours": {"dark": {"screen": "#0b1622", "accent": "x"}}}}))
            .unwrap();
    assert_eq!((sorts(&theme), theme.panel), (vec![Sort::Themes], None));
    assert_eq!(theme.colours.unwrap().0, DARK, "what cannot be read is as Weavr has it");
    let named = entry(serde_json::json!({"name": {"en": "Shelf", "tr": "Işıklı İskele"}})).unwrap();
    assert!(named.fits("isikli", Lang::Tr) && named.fits("İSKELE", Lang::Tr) && !named.fits("liman", Lang::Tr));
}
