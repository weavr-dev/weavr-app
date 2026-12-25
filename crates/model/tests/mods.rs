//! What a mod says about itself, what it may do and what it draws.
#![allow(clippy::unwrap_used)]
use serde_json::{Value, json};
use weavr_app_model::mods::{Kind, Manifest, Permissions, Side, Source, Wrong, allowed_address, id_is_good, plain_line};
use weavr_app_model::parts::{Colour, MOST_PARTS, Part, read};
use weavr_app_model::text::Lang;

fn manifest(more: Value) -> Result<Manifest, Wrong> {
    let mut all = json!({"format": 1, "id": "agent-board", "name": "Agent board", "version": "1.0.0"});
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    Manifest::read(&all.to_string())
}

#[test]
fn the_least_a_mod_says_is_enough() {
    let m = manifest(json!({})).unwrap();
    assert_eq!((m.id.as_str(), m.main.as_str()), ("agent-board", "main.js"));
    assert_eq!(m.name.get(Lang::Tr), "Agent board", "one text is for both languages");
    assert!(m.panel.is_none() && m.permissions.is_empty() && m.commands.is_empty());
}

#[test]
fn names_come_in_the_language_of_the_person() {
    let m = manifest(json!({"name": {"en": "Notes", "tr": "Notlar"}, "about": {"en": "For later"}})).unwrap();
    assert_eq!((m.name.get(Lang::En), m.name.get(Lang::Tr)), ("Notes", "Notlar"));
    assert_eq!(m.about.get(Lang::Tr), "For later");
}

#[test]
fn a_newer_format_is_told_apart_from_a_broken_file() {
    assert_eq!(manifest(json!({"format": 2, "panel": "something new"})), Err(Wrong::Newer));
    assert!(matches!(Manifest::read("{\n \"format\": 1,\n oops"), Err(Wrong::Broken(why)) if why.contains("line 3")));
    assert!(matches!(Manifest::read("[]"), Err(Wrong::Broken(_))));
}

#[test]
fn an_id_is_a_folder_name_and_never_a_path() {
    for good in ["ab", "agent-board", "a1", &"a".repeat(40)] {
        assert!(id_is_good(good), "{good}");
    }
    for bad in ["", "a", "..", "a/b", "a\\b", "A-b", "-ab", "ab-", "a b", "con", "nul", "com1", "çok", &"a".repeat(41)] {
        assert!(!id_is_good(bad), "{bad}");
        assert!(manifest(json!({"id": bad})).is_err(), "{bad}");
    }
}

#[test]
fn the_script_is_in_the_folder() {
    assert_eq!(manifest(json!({"main": "src/start.js"})).unwrap().main, "src/start.js");
    for bad in ["../main.js", "/main.js", "C:/x.js", "a\\b.js", "main.exe", "src/../../x.js", ""] {
        assert!(manifest(json!({"main": bad})).is_err(), "{bad}");
    }
}

#[test]
fn a_panel_has_a_side_and_a_size_that_makes_sense() {
    let panel = |v: Value| manifest(json!({"panel": v})).map(|m| m.panel.unwrap());
    let usual = panel(json!({"side": "right"})).unwrap();
    assert_eq!((usual.side, usual.size), (Side::Right, 320));
    assert_eq!(panel(json!({"side": "top"})).unwrap().size, 160);
    assert_eq!(panel(json!({"side": "left", "size": 5})).unwrap().size, 160);
    assert_eq!(panel(json!({"side": "window", "size": 90000})).unwrap().size, 1200);
    assert!(panel(json!({"side": "behind"})).is_err());
}

#[test]
fn a_permission_nobody_knows_is_refused_and_not_ignored() {
    assert!(manifest(json!({"permissions": {"terminals": true, "files": true}})).is_err());
}

#[test]
fn addresses_and_programs_are_named_plainly() {
    let with = |v: Value| manifest(json!({"permissions": v}));
    let m = with(json!({"net": ["api.github.com"], "run": ["gh"]})).unwrap();
    assert!(m.permissions.net.contains("api.github.com") && m.permissions.run.contains("gh"));
    for bad in ["*", "*.github.com", "https://github.com", "github.com/x", "localhost", "127.0.0.1", "a b.com", "API.com:80", ""]
    {
        assert!(with(json!({"net": [bad]})).is_err(), "{bad}");
    }
    for bad in ["../gh", "C:\\x\\gh.exe", "a/b", "gh --all", ""] {
        assert!(with(json!({"run": [bad]})).is_err(), "{bad}");
    }
}

#[test]
fn only_what_is_new_is_asked_again() {
    let of = |v: Value| serde_json::from_value::<Permissions>(v).unwrap();
    let agreed = of(json!({"terminals": true, "net": ["a.com", "b.com"]}));
    assert!(of(json!({"net": ["b.com"]})).beyond(&agreed).is_empty(), "less is fine");
    let more = of(json!({"terminals": true, "send": true, "net": ["b.com", "c.com"]})).beyond(&agreed);
    assert_eq!(more, of(json!({"send": true, "net": ["c.com"]})));
    assert!(more.net.contains("c.com") && !more.net.contains("b.com"));
}

#[test]
fn a_mod_reaches_only_the_addresses_it_named() {
    let net = ["api.github.com".to_owned()].into();
    for good in ["https://api.github.com", "https://api.github.com/x?y=1#z", "https://API.github.com:443/x"] {
        assert!(allowed_address(good, &net), "{good}");
    }
    for bad in [
        "http://api.github.com/",
        "https://github.com/",
        "https://api.github.com.evil.com/",
        "https://api.github.com@evil.com/",
        "https://evil.com/https://api.github.com/",
        "https://api.github.com:8443/",
        "https://api.github.com\\@evil.com/",
        "https://api.github.com/\n-o x",
        "https://api.github.com/a b",
        "file:///C:/x",
        "",
    ] {
        assert!(!allowed_address(bad, &net), "{bad}");
    }
}

#[test]
fn a_line_for_an_agent_cannot_press_keys() {
    assert_eq!(plain_line("Pull request 12\u{1b}[2J was\r\nmerged\u{3}"), "Pull request 12[2J was merged");
    assert_eq!(plain_line("  a\tb  "), "a b");
    assert_eq!(plain_line("abc\u{202e}def"), "abcdef");
    assert_eq!(plain_line(&"x".repeat(9000)).len(), 4000);
}

#[test]
fn settings_have_a_kind_and_a_value_that_fits() {
    let m = manifest(json!({"settings": [
        {"id": "own", "title": "Only mine", "kind": "switch", "default": true},
        {"id": "sort", "title": "Order", "kind": "choice", "choices": [{"id": "new", "title": "Newest"}, {"id": "old", "title": "Oldest"}]},
        {"id": "repo", "title": "Repository", "kind": "text"}
    ]}))
    .unwrap();
    assert_eq!(m.settings[1].kind, Kind::Choice);
    let kept = json!({"own": "yes", "sort": "old", "gone": 1});
    let kept = kept.as_object().unwrap();
    assert_eq!(m.values(kept), json!({"own": true, "sort": "old", "repo": ""}).as_object().unwrap().clone());
    assert_eq!(m.values(&Default::default())["sort"], "new", "the first one without a default");
    assert!(manifest(json!({"settings": [{"id": "x", "title": "X", "kind": "choice"}]})).is_err(), "nothing to choose from");
}

/// AC-10: where something comes from is a folder here or one on GitHub, and nothing else.
#[test]
fn a_source_is_a_folder_or_a_place_on_github() {
    let words = |typed: &str| Source::read(typed).map(|s| s.words());
    for (typed, is) in [
        ("example/mods", "example/mods"),
        (" example/mods/board@v1 ", "example/mods/board@v1"),
        ("https://github.com/example/mods", "example/mods"),
        ("https://github.com/example/mods.git", "example/mods"),
        ("https://github.com/example/mods/tree/main/a/board/", "example/mods/a/board@main"),
        ("github.com/example/mods/board", "example/mods/board"),
        ("\"C:\\mods\\board\"", "C:\\mods\\board"),
    ] {
        assert_eq!(words(typed).as_deref(), Some(is), "{typed}");
    }
    for bad in ["", "board", "example/../x", "https://example.com/a/b", "http://github.com/a/b", "a/b c", "a/b@", "a/-b", "a//b"]
    {
        assert_eq!(words(bad), None, "{bad}");
    }
}

// ---- what it draws ----

#[test]
fn a_view_becomes_parts() {
    let view = json!({"is": "column", "gap": 8, "of": [
        {"is": "text", "text": "Hello", "colour": "accent", "weight": "bold"},
        "just words",
        null,
        {"is": "button", "text": "Go", "press": 7},
    ]});
    let Part::Group(all) = read(&view).unwrap() else { unreachable!() };
    assert_eq!(all.of.len(), 3, "null draws nothing");
    let Part::Text(text) = &all.of[0] else { unreachable!() };
    assert_eq!((text.colour, text.bold), (Some(Colour::Accent), true));
    let Part::Button(button) = &all.of[2] else { unreachable!() };
    assert_eq!(button.press, Some(7));
}

#[test]
fn what_is_wrong_with_a_view_is_said() {
    assert!(read(&json!({"is": "colum"})).unwrap_err().contains("colum"));
    assert!(read(&json!({"is": "text", "text": "x", "colour": "pinkish"})).unwrap_err().contains("pinkish"));
    assert!(read(&json!({"text": "x"})).unwrap_err().contains("is"));
}

#[test]
fn a_view_has_an_end() {
    let many = json!({"is": "column", "of": vec!["x"; MOST_PARTS + 1]});
    assert!(read(&many).is_err());
    let mut deep = json!("x");
    for _ in 0..60 {
        deep = json!({"is": "row", "of": [deep]});
    }
    assert!(read(&deep).is_err());
    let Part::Text(long) = read(&json!("y".repeat(50_000))).unwrap() else { unreachable!() };
    assert!(long.text.len() <= 8000);
}

#[test]
fn numbers_stay_within_reason() {
    let Part::Group(g) = read(&json!({"is": "row", "gap": -4, "pad": 1e9, "width": "wide", "of": []})).unwrap() else {
        unreachable!()
    };
    assert_eq!((g.gap, g.pad, g.width), (0., 200., None));
    let Part::Bar(bar) = read(&json!({"is": "bar", "value": 7})).unwrap() else { unreachable!() };
    assert_eq!(bar.value, 1.);
}

#[test]
fn a_written_colour_is_possible() {
    let Part::Text(text) = read(&json!({"is": "text", "text": "x", "colour": "#FF8800"})).unwrap() else { unreachable!() };
    assert_eq!(text.colour, Some(Colour::Written(0xFF8800)));
}
