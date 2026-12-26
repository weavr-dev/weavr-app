//! The public list is written by others: what cannot be used is left out, and the rest is shown.
#![allow(clippy::unwrap_used, clippy::panic)]
use weavr_app_model::design::Design;
use weavr_app_model::gallery::read;
use weavr_app_model::mods::{Manifest, Permissions, Source};
use weavr_app_model::text::Lang;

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
            let one = Manifest::read(&std::fs::read_to_string(place.join("mod.json")).unwrap()).unwrap();
            (one.name, one.about, one.permissions)
        };
        assert_eq!((&entry.name, &entry.about, &entry.permissions), (&name, &about, &permissions));
        listed.push(folder.clone());
    }
    let there = ["mods", "designs"].map(|sort| std::fs::read_dir(root.join(sort)).unwrap().count());
    assert_eq!(listed.len(), there.iter().sum::<usize>());
}
