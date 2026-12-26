//! What the guide for authors shows works, and it names what there is.
#![allow(clippy::unwrap_used, clippy::panic)]
use std::collections::BTreeMap;
use std::sync::mpsc::channel;
use std::time::Duration;

use serde_json::json;
use weavr_app_model::calls::COMMANDS;
use weavr_app_model::design::Design;
use weavr_app_model::mods::Manifest;
use weavr_app_model::parts::ICONS;
use weavr_app_mods::{Begin, Limits, Script, Told, start};

const GUIDE: &str = include_str!("../docs/mods.md");

/// The first example in this language that has this text in it.
fn example(language: &str, with: &str) -> String {
    let mut blocks = GUIDE.split("```").skip(1).step_by(2).filter_map(|block| block.strip_prefix(language));
    blocks.find(|block| block.contains(with)).unwrap().to_owned()
}

#[test]
fn the_first_mod_of_the_guide_draws_who_waits() {
    let manifest = Manifest::read(&example("json", "who-waits")).unwrap();
    assert!(manifest.permissions.terminals);
    let files = BTreeMap::from([("main.js".to_owned(), example("js", "weavr.view"))]);
    let one = |id: &str, name: &str, state: &str| json!({"id": id, "name": name, "state": state});
    let world = json!({"language": "en", "terminals": [one("1", "api", "waiting"), one("2", "tests", "working")]});
    let (tell, told) = channel();
    let begin = Begin { world, ..Begin::default() };
    let script = Script { main: "main.js".into(), files };
    let _runs = start("who-waits", script, begin, Limits::default(), move |t| {
        let _ = tell.send(t);
    })
    .unwrap();
    let view = loop {
        match told.recv_timeout(Duration::from_secs(10)).unwrap() {
            Told::Shown(view) => break format!("{view:?}"),
            Told::Wrong(fault) => panic!("{fault:?}"),
            _ => {}
        }
    };
    assert!(view.contains("1 waiting") && view.contains("\"api\"") && !view.contains("\"tests\""), "{view}");
}

#[test]
fn the_design_of_the_guide_can_be_read_whole() {
    let design = Design::read(&example("json", "evening")).unwrap();
    assert!(design.not_used.is_empty(), "{:?}", design.not_used);
    assert_eq!((design.panels.len(), design.panes.gap), (1, 6.));
}

#[test]
fn the_guide_names_every_icon_command_and_permission() {
    let commands = COMMANDS.iter().map(|(name, _)| *name);
    let permissions = ["\"terminals\"", "\"folders\"", "\"notify\"", "\"send\"", "\"net\"", "\"run\""];
    let names = ICONS.iter().copied().chain(commands).map(|name| format!("`{name}`")).chain(permissions.map(str::to_owned));
    let missing: Vec<_> = names.filter(|name| !GUIDE.contains(name.as_str())).collect();
    assert!(missing.is_empty(), "{missing:?}");
}
