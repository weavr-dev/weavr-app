//! What a mod asks for and what it gets: nothing without its permission, and nothing that moves
//! the person around without a press.
#![allow(clippy::unwrap_used)]
use serde_json::{Value, json};
use weavr_app_model::calls::{Call, Refused, read};
use weavr_app_model::keymap::Command;
use weavr_app_model::mods::Permissions;

fn all() -> Permissions {
    serde_json::from_value(json!({
        "terminals": true, "folders": true, "notify": true, "send": true, "net": ["api.example.com"], "run": ["gh"]
    }))
    .unwrap()
}

fn examples() -> Vec<(&'static str, Value)> {
    vec![
        ("go", json!({"terminal": "t1"})),
        ("run", json!({"command": "next-waiting"})),
        ("open", json!({"address": "https://example.com/x"})),
        ("copy", json!({"text": "x"})),
        ("show", Value::Null),
        ("notify", json!({"title": "x", "body": ""})),
        ("send", json!({"terminal": "t1", "line": "hello"})),
        ("fetch", json!({"address": "https://api.example.com/", "method": "GET", "headers": {}, "body": null})),
        ("exec", json!({"program": "gh", "args": ["pr", "list"], "input": null, "folder": null})),
    ]
}

/// AC-2, AC-8.
#[test]
fn each_call_needs_its_permission_or_a_press() {
    let none = Permissions::default();
    for (name, about) in examples() {
        assert!(read(name, &about, &all(), true).is_ok(), "{name}");
        let needs_a_press = ["go", "run", "open", "copy", "show"].contains(&name);
        assert_eq!(read(name, &about, &all(), false) == Err(Refused::NoPress), needs_a_press, "{name}");
        let without = read(name, &about, &none, true);
        let free = ["run", "open", "copy", "show"].contains(&name);
        assert_eq!(matches!(without, Err(Refused::NoPermission(_))), !free, "{name}: {without:?}");
    }
}

#[test]
fn its_own_data_and_panel_need_nothing() {
    let none = Permissions::default();
    let keep = read("keep", &json!({"key": "a", "value": [1]}), &none, false);
    assert_eq!(keep, Ok(Call::Keep { key: "a".into(), value: Some(json!([1])) }));
    assert_eq!(read("keep", &json!({"key": "a"}), &none, false), Ok(Call::Keep { key: "a".into(), value: None }));
    assert_eq!(read("hide", &Value::Null, &none, false), Ok(Call::Hide));
}

/// None of them ends, shares, answers, closes or pastes.
#[test]
fn only_commands_that_do_no_harm_can_be_run() {
    let run = |command: &str| read("run", &json!({"command": command}), &all(), true);
    assert_eq!(run("next-waiting"), Ok(Call::Run(Command::NextWaiting)));
    for no in ["end-program", "close-tab", "share", "paste", "cut-browsers", "continue-all", "to-background", ""] {
        assert!(matches!(run(no), Err(Refused::Wrong(_))), "{no}");
    }
}

/// AC-3.
#[test]
fn only_what_is_listed_is_reached_and_started() {
    let fetch = |address: &str| read("fetch", &json!({"address": address, "method": "GET", "headers": {}}), &all(), false);
    assert!(fetch("https://api.example.com/a").is_ok());
    assert_eq!(fetch("https://example.com/a"), Err(Refused::Address("https://example.com/a".into())));
    let exec = |program: &str| read("exec", &json!({"program": program, "args": []}), &all(), false);
    assert!(exec("gh").is_ok());
    for no in ["git", "gh.exe", "C:\\x\\gh", "GH"] {
        assert_eq!(exec(no), Err(Refused::Program(no.into())), "{no}");
    }
}

/// A header is one line: nothing in it can add another one or an option.
#[test]
fn requests_are_plain() {
    let with = |method: &str, headers: Value| {
        read("fetch", &json!({"address": "https://api.example.com/", "method": method, "headers": headers}), &all(), false)
    };
    assert!(with("post", json!({"X-One": "a", "Accept": "text/plain"})).is_ok(), "any case");
    assert!(with("TRACE", json!({})).is_err() && with("GET\r\nX: y", json!({})).is_err());
    for bad in [json!({"@file": "x"}), json!({"A b": "x"}), json!({"A": "x\r\nB: y"}), json!({"": "x"}), json!({"Host": "x.com"})]
    {
        assert!(with("GET", bad.clone()).is_err(), "{bad}");
    }
}

/// AC-7.
#[test]
fn a_line_for_an_agent_is_plain_and_not_empty() {
    let send = |line: &str| read("send", &json!({"terminal": "t1", "line": line}), &all(), false);
    assert_eq!(send("look\nat\u{1b}[A this"), Ok(Call::Send { terminal: "t1".into(), line: "look at[A this".into() }));
    assert!(send(" \u{3}\n ").is_err());
}

#[test]
fn a_call_nobody_knows_is_told() {
    assert!(matches!(read("delete", &Value::Null, &all(), true), Err(Refused::Wrong(_))));
    assert!(matches!(read("go", &json!({"to": 1}), &all(), true), Err(Refused::Wrong(_))));
    assert_eq!(Refused::NoPermission("send").to_string(), "the permission `send` is missing");
}
