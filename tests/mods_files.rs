//! Mods and designs on the disk: they come in whole, only from where they are, and go without a
//! trace.
#![allow(clippy::unwrap_used, clippy::panic)]
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;
use weavr_app::mods::bring::{Brought, InTheWay, Trouble, Wish, prepare};
use weavr_app::mods::store::{Came, Decided, Kept, Store, files_in, print};
use weavr_app::program::version;
use weavr_app_model::design::Design;
use weavr_app_model::mods::{Manifest, Side, Source, Version, Wrong};

struct Place(PathBuf);

fn bring(wish: &Wish, root: &Path, here: &Decided) -> Result<Brought, Trouble> {
    prepare(wish, root, here, None)?.place().map_err(|not| not.why)
}

impl Place {
    fn new(name: &str) -> Place {
        let folder = std::env::temp_dir().join(format!("weavr-mods-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Place(folder)
    }

    fn write(&self, name: &str, text: &str) {
        let file = self.0.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn a_mod(&self, folder: &str, id: &str) {
        self.write(&format!("{folder}/mod.json"), &json!({"format": 1, "id": id, "name": id}).to_string());
        self.write(&format!("{folder}/main.js"), "weavr.view(() => 'hello')");
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    fn from(&self, folder: &str) -> Source {
        Source::Folder(self.0.join(folder).display().to_string())
    }

    /// Nothing is known about what is here.
    fn bring(&self, folder: &str) -> Result<Brought, Trouble> {
        self.bring_as(folder, None, &Decided::default())
    }

    fn bring_as(&self, folder: &str, is_design: Option<bool>, here: &Decided) -> Result<Brought, Trouble> {
        bring(&Wish { source: self.from(folder), is_design, sure: false, listed: false }, &self.home(), here)
    }

    /// What the app notes about the mod that is here now.
    fn noted(&self, id: &str, folder: &str) -> Decided {
        let print = print(&self.home().join("mods").join(id));
        let kept = Kept { from: self.from(folder).words(), print, ..Default::default() };
        Decided { mods: [(id.to_owned(), kept)].into(), ..Default::default() }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn names(folder: &Path) -> Vec<String> {
    files_in(folder).into_iter().map(|(name, ..)| name).collect()
}

/// AC-1.
#[test]
fn a_mod_is_copied_found_and_removed_without_a_trace() {
    let place = Place::new("copy");
    place.a_mod("board", "agent-board");
    place.write("board/lib/words.js", "export const hi = 1;");
    place.write("board/.git/config", "x");
    assert_eq!(place.bring("board"), Ok(Brought::Mod("agent-board".into())));

    let store = Store::new(&place.home());
    let found = store.found::<Manifest>();
    assert_eq!((found.len(), found[0].id.as_str()), (1, "agent-board"));
    assert_eq!(names(&found[0].folder), ["lib/words.js", "main.js", "mod.json"], "nothing hidden");
    let script = Store::scripts(&found[0].folder, "main.js").unwrap();
    assert_eq!(script.files.len(), 2);
    assert!(Store::scripts(&found[0].folder, "other.js").is_err());

    store.keep("agent-board", json!({"seen": 1}).as_object().unwrap()).unwrap();
    assert_eq!(store.data("agent-board")["seen"], 1);
    store.remove::<Manifest>("agent-board").unwrap();
    assert!(store.found::<Manifest>().is_empty() && store.data("agent-board").is_empty());
    assert!(names(&place.home()).is_empty(), "{:?}", names(&place.home()));
    assert!(place.0.join("board/main.js").is_file(), "where it came from is not touched");
}

#[test]
fn a_newer_one_takes_the_place_of_the_old_one_whole() {
    let place = Place::new("again");
    place.a_mod("board", "agent-board");
    place.write("board/old.js", "");
    place.bring("board").unwrap();
    let store = Store::new(&place.home());
    let before = store.found::<Manifest>()[0].stamp;
    std::fs::remove_file(place.0.join("board/old.js")).unwrap();
    place.bring_as("board", None, &place.noted("agent-board", "board")).unwrap();
    let after = &store.found::<Manifest>()[0];
    assert_eq!(names(&after.folder), ["main.js", "mod.json"]);
    assert_ne!(before, after.stamp);
}

/// On Windows a folder cannot be renamed while a program has one of its files open, and a virus
/// scanner has that for a moment after the file was written.
#[test]
fn a_file_that_is_held_for_a_moment_does_not_keep_a_newer_one_out() {
    let place = Place::new("held");
    place.a_mod("board", "agent-board");
    place.bring("board").unwrap();
    let noted = place.noted("agent-board", "board");
    place.write("board/main.js", "newer");
    let file = place.home().join("mods/agent-board/main.js");
    let held = std::fs::File::open(&file).unwrap();
    let scanner = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        drop(held);
    });
    let done = place.bring_as("board", None, &noted);
    scanner.join().unwrap();
    assert_eq!(done, Ok(Brought::Mod("agent-board".into())));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "newer");
}

/// Somebody has the file open in a program of their own: that is said, and the old one stays whole.
#[cfg(windows)]
#[test]
fn a_file_that_stays_held_leaves_the_old_one_as_it_was() {
    let place = Place::new("kept-open");
    place.a_mod("board", "agent-board");
    place.bring("board").unwrap();
    let noted = place.noted("agent-board", "board");
    place.write("board/main.js", "newer");
    let file = place.home().join("mods/agent-board/main.js");
    let before = std::fs::read_to_string(&file).unwrap();
    let _held = std::fs::File::open(&file).unwrap();
    assert!(matches!(place.bring_as("board", None, &noted), Err(Trouble::NotSaved(_))));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    assert_eq!(names(&place.home().join("mods/agent-board")), ["main.js", "mod.json"]);
}

/// The old one is out of the way already when the new one does not get its place.
#[test]
fn the_old_one_comes_back_with_what_it_kept() {
    let place = Place::new("back");
    place.a_mod("board", "agent-board");
    place.a_mod("theirs", "agent-board");
    place.write("theirs/main.js", "theirs");
    place.bring("board").unwrap();
    place.write("home/mods-data/agent-board.json", r#"{"seen": 1}"#);
    let sure = Wish { source: place.from("theirs"), is_design: None, sure: true, listed: false };
    let mut ready = prepare(&sure, &place.home(), &place.noted("agent-board", "board"), None).unwrap();
    ready.anew = vec!["agent-board".to_owned()];
    let workshop = std::fs::read_dir(place.home()).unwrap().flatten().map(|entry| entry.path());
    let workshop = workshop.into_iter().find(|path| path.file_name().unwrap().to_string_lossy().starts_with("mods-new")).unwrap();
    std::fs::remove_dir_all(workshop.join("mods-agent-board")).unwrap();
    let not = ready.place().unwrap_err();
    assert!(matches!(not.why, Trouble::NotSaved(_)));
    assert_eq!(not.still_there.as_deref(), Some("agent-board"));
    assert_ne!(std::fs::read_to_string(place.home().join("mods/agent-board/main.js")).unwrap(), "theirs");
    assert_eq!(Store::new(&place.home()).data("agent-board")["seen"], 1);
    assert!(!workshop.exists());
}

/// U-4, U-5 (AC-8).
#[test]
fn a_copy_that_is_not_known_to_be_as_it_came_is_not_replaced() {
    let place = Place::new("replace");
    place.a_mod("board", "agent-board");
    place.a_mod("theirs", "agent-board");
    place.write("theirs/main.js", "theirs");
    place.bring("board").unwrap();
    let noted = place.noted("agent-board", "board");
    let refused = |folder: &str, here: &Decided| match place.bring_as(folder, Some(false), here) {
        Err(Trouble::InTheWay(id, false, why)) if id == "agent-board" => Some(why),
        Ok(_) => None,
        other => panic!("{other:?}"),
    };
    assert_eq!(refused("theirs", &noted), Some(InTheWay::Other(place.from("board").words())));
    assert_eq!(refused("board", &Decided::default()), Some(InTheWay::Other(String::new())));
    let mut before = noted.clone();
    before.mods.get_mut("agent-board").unwrap().print = None;
    assert_eq!(refused("board", &before), Some(InTheWay::NotNoted));
    // A new file is a change as well, and a file that was written again as it was is none.
    let file = place.home().join("mods/agent-board/main.js");
    let text = std::fs::read(&file).unwrap();
    std::fs::write(&file, &text).unwrap();
    assert_eq!(refused("board", &noted), None);
    place.write("home/mods/agent-board/notes.txt", "mine");
    assert_eq!(refused("board", &noted), Some(InTheWay::Changed));
    assert!(place.home().join("mods/agent-board/notes.txt").is_file(), "it is still there");
    std::fs::remove_file(place.home().join("mods/agent-board/notes.txt")).unwrap();
    std::fs::write(&file, "mine").unwrap();
    assert_eq!(refused("board", &noted), Some(InTheWay::Changed));
    // Somebody said yes.
    let sure = Wish { source: place.from("theirs"), is_design: None, sure: true, listed: false };
    assert_eq!(bring(&sure, &place.home(), &noted), Ok(Brought::Mod("agent-board".into())));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "theirs");
}

/// I-1.
#[test]
fn what_was_offered_as_a_theme_is_brought_in_as_one() {
    let place = Place::new("both");
    place.a_mod("both", "notes");
    place.write("both/design.json", &json!({"format": 1, "id": "calm", "name": "Calm"}).to_string());
    let bring = |is_design| place.bring_as("both", is_design, &Decided::default());
    assert_eq!(bring(Some(true)), Ok(Brought::Design("calm".into(), Vec::new())));
    assert!(!place.home().join("mods").exists());
    assert_eq!(bring(Some(false)), Ok(Brought::Mod("notes".into())));
    place.a_mod("only", "other");
    assert_eq!(place.bring_as("only", Some(true), &Decided::default()), Err(Trouble::Nothing));
}

/// U-6 (AC-10). Until version 1.0.7 nothing was noted for a design.
#[test]
fn the_themes_that_came_with_the_app_are_known() {
    let mut decided = Decided::default();
    let words = |decided: &Decided, id: &str| decided.came(id, true).0.map(|from| from.words());
    assert_eq!(words(&decided, "paper").as_deref(), Some("weavr-dev/theme-paper"));
    assert_eq!(words(&decided, "calm"), None);
    assert_eq!(decided.came("paper", false), (None, None), "a mod with that id is another thing");
    decided.designs.insert("paper".into(), Came { from: "can/paper".into(), print: Some("1".into()) });
    assert_eq!(words(&decided, "paper").as_deref(), Some("can/paper"));
}

#[test]
fn what_cannot_be_used_is_not_brought_in() {
    let place = Place::new("wrong");
    place.write("empty/readme.txt", "");
    assert_eq!(place.bring("empty"), Err(Trouble::Nothing));
    assert_eq!(place.bring("missing"), Err(Trouble::NoFolder));
    place.write("later/mod.json", r#"{"format": 7}"#);
    assert_eq!(place.bring("later"), Err(Trouble::Wrong(Wrong::Newer)));
    // The number of this app is known, and one that needs more does not take the place of another.
    assert_eq!(version().to_string(), env!("CARGO_PKG_VERSION"));
    let needs = Version::new(900, 0, 1);
    place.write("needs/mod.json", &format!(r#"{{"format": 1, "id": "notes", "name": "Notes", "needs": "{needs}"}}"#));
    assert_eq!(place.bring("needs"), Err(Trouble::Wrong(Wrong::Needs(needs))));
    place.write("broken/mod.json", "{");
    assert!(matches!(place.bring("broken"), Err(Trouble::Wrong(Wrong::Broken(_)))));
    // AC-10.
    place.a_mod("large", "large-one");
    let file = std::fs::File::create(place.0.join("large/picture.bin")).unwrap();
    file.set_len(30 << 20).unwrap();
    assert_eq!(place.bring("large"), Err(Trouble::TooLarge));
    assert!(names(&place.home()).is_empty());
}

#[test]
fn a_design_brings_its_mods_and_changes_none_that_is_here() {
    let place = Place::new("design");
    let design = json!({"format": 1, "id": "calm", "name": "Calm", "panels": [{"mod": "agent-board", "side": "left"}]});
    place.write("calm/design.json", &design.to_string());
    place.a_mod("calm/mods/agent-board", "agent-board");
    place.a_mod("calm/mods/notes", "notes");
    place.a_mod("mine", "notes");
    place.write("mine/main.js", "mine");
    place.bring("mine").unwrap();
    assert_eq!(place.bring("calm"), Ok(Brought::Design("calm".into(), vec!["agent-board".into()])));
    let store = Store::new(&place.home());
    assert!(store.found::<Design>()[0].what.is_ok());
    let notes = store.folder::<Manifest>().join("notes/main.js");
    assert_eq!(std::fs::read_to_string(notes).unwrap(), "mine");
}

/// An author may work in the folder itself, or put a link to their own there.
#[test]
fn a_folder_with_another_name_than_its_id_is_told() {
    let place = Place::new("name");
    place.a_mod("home/mods/board", "agent-board");
    let found = Store::new(&place.home()).found::<Manifest>();
    assert_eq!(found.len(), 1);
    assert!(matches!(&found[0].what, Err(Wrong::Broken(why)) if why.contains("board")));
}

#[test]
fn decisions_are_kept_and_a_broken_file_starts_anew() {
    let place = Place::new("decided");
    let store = Store::new(&place.home());
    assert_eq!(store.decided(), Decided::default());
    let mut decided = Decided { design: Some("calm".into()), ..Default::default() };
    decided.mods.insert("notes".into(), Kept { on: true, size: Some(300), ..Default::default() });
    store.decide(&decided).unwrap();
    assert_eq!(store.decided(), decided);
    place.write("home/mods.json", "{");
    assert_eq!(store.decided(), Decided::default());
}

/// `arrange-4` AC-3: a place that is broken, or that only a later app knows, is the usual one, and
/// what was agreed to stays.
#[test]
fn a_broken_place_of_a_panel_loses_no_other_decision() {
    let place = Place::new("places");
    let store = Store::new(&place.home());
    let mut decided = Decided { design: Some("calm".into()), always_ask: true, ..Default::default() };
    let agreed: weavr_app_model::mods::Permissions = serde_json::from_value(serde_json::json!({"send": true})).unwrap();
    let kept = Kept { on: true, agreed, from: "elif/notes".into(), ..Default::default() };
    decided.mods.insert("notes".into(), kept.clone());
    decided.mods.insert("board".into(), Kept { side: Some(Side::Left), size: Some(300), small: true, ..kept });
    store.decide(&decided).unwrap();
    assert_eq!(store.decided(), decided);
    let file = place.home().join("mods.json");
    let written: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    for (what, broken) in [
        ("side", serde_json::json!("inside")),
        ("side", serde_json::json!(4)),
        ("size", serde_json::json!(-3)),
        ("size", serde_json::json!("wide")),
        ("small", serde_json::json!("yes")),
        ("hidden", serde_json::json!(null)),
        ("buttons", serde_json::json!("some")),
    ] {
        let mut now = written.clone();
        now["mods"]["notes"][what] = broken.clone();
        // A field that a later app adds is passed over too.
        now["mods"]["notes"]["corner"] = "upper".into();
        std::fs::write(&file, now.to_string()).unwrap();
        assert_eq!(store.decided(), decided, "{what}: {broken}");
    }
}

/// `mods-3` AC-11, `mods-4` AC-2: an earlier app stops at a permission that it does not know.
/// Such a one stands beside what was agreed to, so that one reads all the rest and asks for this one again.
#[test]
fn what_an_earlier_app_does_not_know_is_written_beside_the_other_permissions() {
    let place = Place::new("act");
    let store = Store::new(&place.home());
    let mut decided = Decided::default();
    let agreed = serde_json::from_value(serde_json::json!({"send": true, "act": true, "logins": true})).unwrap();
    decided.mods.insert("rules".into(), Kept { on: true, agreed, ..Default::default() });
    decided.mods.insert("notes".into(), Kept { on: true, ..Default::default() });
    store.decide(&decided).unwrap();
    assert_eq!(store.decided(), decided);
    let written = std::fs::read_to_string(place.home().join("mods.json")).unwrap();
    let written: serde_json::Value = serde_json::from_str(&written).unwrap();
    let (rules, notes) = (&written["mods"]["rules"], &written["mods"]["notes"]);
    for name in ["act", "logins"] {
        assert_eq!((rules["agreed"].get(name), rules[name].as_bool(), notes.get(name)), (None, Some(true), None), "{name}");
    }
}

/// Whoever makes a mod names its folder by hand, and has to see what is wrong with it.
#[test]
fn a_folder_that_is_not_named_like_an_id_is_shown_with_the_reason() {
    let place = Place::new("names");
    for folder in ["My Board", "agent_board", ".kept-apart", "agent-board"] {
        place.a_mod(&format!("home/mods/{folder}"), "agent-board");
    }
    place.write("home/designs/Night Sky/design.json", "{}");
    // Tools put such folders beside the mods; they are none.
    place.write("home/mods/node_modules/left/index.js", "");
    let store = Store::new(&place.home());
    let ids = |found: Vec<weavr_app::mods::store::Found<Manifest>>| found.into_iter().map(|one| one.id).collect::<Vec<_>>();
    assert_eq!(ids(store.found()), ["My Board", "agent-board", "agent_board"]);
    for one in store.found::<Manifest>().iter().filter(|one| one.id != "agent-board") {
        let Err(Wrong::Broken(why)) = &one.what else { panic!("{:?}", one.what) };
        assert!(why.contains("folder") && why.contains("lower-case letters"), "{why}");
    }
    assert_eq!(store.found::<Design>().len(), 1);

    // What is in the list can be taken from it, and nothing else.
    store.remove::<Manifest>("My Board").unwrap();
    assert_eq!(ids(store.found()), ["agent-board", "agent_board"]);
    for other in ["My Board", ".", "..", "../mods", "agent_board/", ""] {
        assert!(store.remove::<Manifest>(other).is_err(), "{other}");
    }
    assert_eq!(ids(store.found()), ["agent-board", "agent_board"]);
}

#[test]
fn nothing_outside_is_removed_and_too_much_is_not_kept() {
    let place = Place::new("outside");
    place.write("other/file.txt", "x");
    let store = Store::new(&place.home());
    assert!(store.remove::<Manifest>("../other").is_err() && store.remove::<Manifest>("..").is_err());
    assert!(place.0.join("other/file.txt").is_file());
    let much = json!({"x": "y".repeat(2 << 20)});
    assert!(store.keep("notes", much.as_object().unwrap()).is_err());
}
