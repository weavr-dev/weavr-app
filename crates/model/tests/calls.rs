//! What a mod asks for and what it gets: nothing without its permission, and nothing that moves
//! the person around without a press.
#![allow(clippy::unwrap_used)]
use serde_json::{Value, json};
use weavr_app_model::calls::{Call, Refused, Start, read};
use weavr_app_model::keymap::Command;
use weavr_app_model::mods::Permissions;

fn all() -> Permissions {
    serde_json::from_value(json!({
        "terminals": true, "folders": true, "notify": true, "send": true, "act": true, "net": ["api.example.com"],
        "run": ["gh"], "logins": true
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
        ("start", json!({"agent": "codex", "workspace": "shop-api", "task": "hello"})),
        ("fetch", json!({"address": "https://api.example.com/", "method": "GET", "headers": {}, "body": null})),
        ("logins", Value::Null),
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

/// AC-1: one that may start agents gives no line to one that is there, and the other way round.
#[test]
fn starting_an_agent_is_a_permission_of_its_own() {
    let may = |what: &str| serde_json::from_value::<Permissions>(json!({what: true})).unwrap();
    let get = |name: &str, may: &Permissions| {
        let about = examples().into_iter().find(|(one, _)| *one == name).unwrap().1;
        read(name, &about, may, true)
    };
    assert!(get("start", &may("act")).is_ok());
    assert_eq!(get("start", &may("send")), Err(Refused::NoPermission("act")));
    assert_eq!(get("send", &may("act")), Err(Refused::NoPermission("send")));
}

/// S-2.
#[test]
fn a_task_is_one_line_and_stays_whole() {
    let start = |task: &str| {
        let about = json!({"agent": "codex", "workspace": "shop-api", "name": "review", "task": task});
        read("start", &about, &all(), false)
    };
    let same = "--help \"$HOME\" 'x' & del %PATH% | more; `whoami` ğüş";
    let whole = Start { agent: "codex".into(), workspace: "shop-api".into(), name: Some("review".into()), task: same.into() };
    assert_eq!(start(same), Ok(Call::Start(whole)));
    let of_signs = start("look\r\nat\u{3} it\t \u{1b}[31mnow\u{0}");
    assert!(matches!(&of_signs, Ok(Call::Start(one)) if one.task == "look at it [31mnow"), "{of_signs:?}");
    assert!(start(&"ş".repeat(4000)).is_ok());
    for no in ["", " \n\u{7}", &"a".repeat(4001)] {
        assert!(matches!(start(no), Err(Refused::Wrong(_))), "{}", no.len());
    }
    for about in
        [json!({"agent": "codex", "workspace": "shop-api"}), json!({"agent": 7, "workspace": "x", "task": "y"}), Value::Null]
    {
        assert!(matches!(read("start", &about, &all(), true), Err(Refused::Wrong(_))), "{about}");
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

/// `mods-4` AC-1, AC-3.
#[test]
fn gh_works_for_another_login_only_with_the_permission_for_that() {
    let exec = |program: &str, login: Value, may: &Permissions| {
        read("exec", &json!({"program": program, "args": ["api", "user"], "as": login}), may, false)
    };
    let mut may = all();
    assert!(matches!(exec("gh", json!("elif"), &may), Ok(Call::Exec(one)) if one.login.as_deref() == Some("elif")));
    assert!(matches!(exec("gh", Value::Null, &may), Ok(Call::Exec(one)) if one.login.is_none()));
    for no in [json!("--help"), json!("a b"), json!(""), json!(7)] {
        assert!(matches!(exec("gh", no.clone(), &may), Err(Refused::Wrong(_))), "{no}");
    }
    may.run.insert("git".into());
    assert!(matches!(exec("git", json!("elif"), &may), Err(Refused::Wrong(_))), "that has no logins");
    may.logins = false;
    assert_eq!(exec("gh", json!("elif"), &may), Err(Refused::NoPermission("logins")));
    assert!(exec("gh", Value::Null, &may).is_ok());
    assert_eq!(read("logins", &Value::Null, &may, true), Err(Refused::NoPermission("logins")));
    let without_gh = Permissions { logins: true, ..Permissions::default() };
    assert_eq!(read("logins", &Value::Null, &without_gh, true), Err(Refused::NoPermission("run")));
}

#[test]
fn a_mod_does_not_log_in_or_out() {
    let exec = |program: &str, args: Value| {
        let may = Permissions { run: [program.to_owned()].into(), ..Permissions::default() };
        read("exec", &json!({"program": program, "args": args}), &may, false)
    };
    for program in ["gh", "gh.exe"] {
        assert!(matches!(exec(program, json!(["auth", "switch"])), Err(Refused::Wrong(_))), "{program}");
        assert!(exec(program, json!(["api", "user"])).is_ok());
    }
    assert!(exec("git", json!(["auth"])).is_ok());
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

/// An agent runs a line that begins with `!` in its shell, and asks nobody.
#[test]
fn a_line_for_an_agent_is_no_command_of_its_shell() {
    let send = |line: &str| read("send", &json!({"terminal": "t1", "line": line}), &all(), false);
    for line in ["!ls", "  !ls", "\n!ls", "\u{1b}!ls", "\u{202e}!ls", "!"] {
        assert!(matches!(send(line), Err(Refused::Wrong(_))), "{line:?}");
    }
    for line in ["/review", "Stop! Then look again.", "Why does `!ready` hold?"] {
        assert!(send(line).is_ok(), "{line}");
    }
}

#[test]
fn a_call_nobody_knows_is_told() {
    assert!(matches!(read("delete", &Value::Null, &all(), true), Err(Refused::Wrong(_))));
    assert!(matches!(read("go", &json!({"to": 1}), &all(), true), Err(Refused::Wrong(_))));
    assert_eq!(Refused::NoPermission("send").to_string(), "the permission `send` is missing");
}
