//! What the guide for authors shows works, and it names what there is.
#![allow(clippy::unwrap_used, clippy::panic)]
use std::collections::BTreeMap;
use std::sync::mpsc::channel;
use std::time::Duration;

use serde_json::{Value, json};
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
    let manifest = Manifest::read(&example("json", "who-waits"), weavr_app::program::version()).unwrap();
    assert!(manifest.permissions.terminals);
    let one = |id: &str, name: &str, state: &str| json!({"id": id, "name": name, "state": state});
    let world = json!({"language": "en", "terminals": [one("1", "api", "waiting"), one("2", "tests", "working")]});
    let view = shown(example("js", "weavr.view"), world);
    assert!(view.contains("1 waiting") && view.contains("\"api\"") && !view.contains("\"tests\""), "{view}");
}

#[test]
fn the_picture_of_the_guide_is_drawn() {
    let view = shown(format!("weavr.view(() => {});", example("js", "ui.ring").trim().trim_end_matches(';')), json!({}));
    assert!(view.contains("Ring") && view.contains("\"Passed\"") && view.contains("\"1 failed\""), "{view}");
}

/// `mods-5`: the examples of the parts for forms.
#[test]
fn the_choices_and_the_order_of_the_guide_are_drawn() {
    let of = |with: &str, begin: &str, world: Value| {
        shown(format!("{begin} weavr.view(() => {});", example("js", with).trim().trim_end_matches(';')), world)
    };
    let view = of("many: true", "let chosen = ['docs'];", json!({}));
    assert!(view.contains("many: true, ticked: [\"docs\"]") && view.contains("Written(14105162)"), "{view}");
    let terminal = json!({"id": "1", "name": "refunds", "workspace": "shop", "agent": "Demo Agent", "state": "waiting"});
    let view = of("group: one.workspace", "let who = 'any';", json!({"terminals": [terminal]}));
    assert!(view.contains("group: \"shop\", about: \"Demo Agent\", state: Some(\"waiting\")"), "{view}");
    let view = of("order: (from, to)", "let steps = ['one', 'two'];", json!({}));
    assert!(view.contains("order: Some(") && view.contains("\"two\""), "{view}");
}

/// What a mod with this script shows first.
fn shown(script: String, world: Value) -> String {
    let files = BTreeMap::from([("main.js".to_owned(), script)]);
    let (tell, told) = channel();
    let begin = Begin { world, ..Begin::default() };
    let script = Script { main: "main.js".into(), files };
    let _runs = start("who-waits", script, begin, Limits::default(), move |t| {
        let _ = tell.send(t);
    })
    .unwrap();
    loop {
        match told.recv_timeout(Duration::from_secs(10)).unwrap() {
            Told::Shown(view) => break format!("{view:?}"),
            Told::Wrong(fault) => panic!("{fault:?}"),
            _ => {}
        }
    }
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
    let permissions = ["\"terminals\"", "\"folders\"", "\"notify\"", "\"send\"", "\"act\"", "\"logins\"", "\"net\"", "\"run\""];
    let names = ICONS.iter().copied().chain(commands).map(|name| format!("`{name}`")).chain(permissions.map(str::to_owned));
    let missing: Vec<_> = names.filter(|name| !GUIDE.contains(name.as_str())).collect();
    assert!(missing.is_empty(), "{missing:?}");
}
