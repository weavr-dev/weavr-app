//! Mods and designs on the disk: they come in whole, only from where they are, and go without a
//! trace.
#![allow(clippy::unwrap_used)]
use std::path::{Path, PathBuf};

use serde_json::json;
use weavr_app::mods::bring::{Brought, Trouble, bring};
use weavr_app::mods::store::{Decided, Kept, Store, files_in};
use weavr_app_model::design::Design;
use weavr_app_model::mods::{Manifest, Source, Wrong};

struct Place(PathBuf);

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

    fn bring(&self, folder: &str) -> Result<Brought, Trouble> {
        bring(&Source::Folder(self.0.join(folder).display().to_string()), &self.home())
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
    place.bring("board").unwrap();
    let after = &store.found::<Manifest>()[0];
    assert_eq!(names(&after.folder), ["main.js", "mod.json"]);
    assert_ne!(before, after.stamp);
}

#[test]
fn what_cannot_be_used_is_not_brought_in() {
    let place = Place::new("wrong");
    place.write("empty/readme.txt", "");
    assert_eq!(place.bring("empty"), Err(Trouble::Nothing));
    assert_eq!(place.bring("missing"), Err(Trouble::NoFolder));
    place.write("later/mod.json", r#"{"format": 7}"#);
    assert_eq!(place.bring("later"), Err(Trouble::Wrong(Wrong::Newer)));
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
    place.a_mod("home/mods/Not Good", "agent-board");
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
