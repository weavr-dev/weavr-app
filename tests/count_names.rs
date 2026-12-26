//! Which mods the app names for the daily count (`count-1`, AC-3).
#![allow(clippy::unwrap_used)]
use weavr_app::mods::store::{Came, Decided, Kept};

fn on(from: &str, listed: Option<bool>) -> Kept {
    Kept { on: true, from: from.into(), listed, ..Kept::default() }
}

fn decided(mods: &[(&str, Kept)]) -> Decided {
    Decided { mods: mods.iter().map(|(id, kept)| ((*id).to_owned(), kept.clone())).collect(), ..Decided::default() }
}

#[test]
fn ac_3_only_a_mod_of_the_gallery_that_is_on_is_named() {
    let commit = "a".repeat(40);
    let at = |place: &str| format!("{place}@{commit}");
    let names = |from: &str, listed| decided(&[("clock", on(from, listed))]).counted(|_| true);
    let nobody: [&str; 0] = [];

    // In the gallery: without the folder, the commit or capital letters.
    assert_eq!(names(&at("Elif/Clock/mods/small"), Some(true)), ["elif/clock"]);
    // Nobody has seen a list yet: only what is ours for sure.
    assert_eq!(names(&at("weavr-dev/mod-clock"), None), ["weavr-dev/mod-clock"]);
    assert_eq!(names("weavr", None), ["weavr-dev/mod-clock"], "it came with the app once");
    for other in ["elif/clock", "elif/mod-clock", "weavr-dev/theme-paper", "weavr-dev/weavr-app/examples/clock"] {
        assert_eq!(names(&at(other), None), nobody, "{other}");
    }
    // It was taken off the list, ours too.
    assert_eq!(names(&at("elif/clock"), Some(false)), nobody);
    assert_eq!(names(&at("weavr-dev/mod-clock"), Some(false)), nobody);
    // A folder of this computer, whatever is noted beside it, and a mod nobody knows the place of.
    for folder in ["C:\\code\\weavr-dev\\mod-clock", "/code/weavr-dev/mod-clock", ""] {
        assert_eq!(names(folder, Some(true)), nobody, "{folder}");
    }
}

#[test]
fn ac_3_a_mod_that_is_off_or_gone_and_a_theme_are_not_named() {
    let mut all = decided(&[("clock", on("elif/clock", Some(true))), ("notes", on("elif/notes", Some(true)))]);
    all.design = Some("dusk".into());
    all.designs.insert("dusk".into(), Came { from: "weavr-dev/mod-dusk".into(), print: None });
    assert_eq!(all.counted(|_| true), ["elif/clock", "elif/notes"]);
    assert_eq!(all.counted(|id| id != "clock"), ["elif/notes"], "its folder is gone");
    all.mods.get_mut("notes").unwrap().on = false;
    assert_eq!(all.counted(|_| true), ["elif/clock"]);
}

/// One name that the service does not take would spoil them all.
#[test]
fn ac_3_every_name_is_one_that_the_service_takes() {
    let two = decided(&[("clock", on("elif/both/clock", Some(true))), ("notes", on("Elif/both/notes", Some(true)))]);
    assert_eq!(two.counted(|_| true), ["elif/both"], "two mods of one repository are one name");
    let longest = format!("{}/{}", "o".repeat(39), "r".repeat(100));
    let too_long = format!("{}/clock", "o".repeat(40));
    let odd = decided(&[("a1", on(&longest, Some(true))), ("a2", on(&too_long, Some(true)))]);
    assert_eq!(odd.counted(|_| true), [longest]);
    let many: Vec<_> = (0..51).rev().map(|n| format!("m{n:02}")).collect();
    let many: Vec<_> = many.iter().map(|id| (id.as_str(), on(&format!("elif/{id}"), Some(true)))).collect();
    let named = decided(&many).counted(|_| true);
    assert_eq!((named.len(), named[0].as_str(), named[49].as_str()), (50, "elif/m00", "elif/m49"));
}

/// What was written down before the count says nothing about it.
#[test]
fn an_earlier_file_is_read_as_before() {
    let old = r#"{"mods": {"clock": {"on": true, "from": "elif/clock"}}}"#;
    let read: Decided = serde_json::from_str(old).unwrap();
    assert_eq!(read.mods["clock"], on("elif/clock", None));
}
