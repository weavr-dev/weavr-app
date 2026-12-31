//! What a mod says about itself, what it may do and what it draws.
#![allow(clippy::unwrap_used)]
use serde_json::{Value, json};
use weavr_app_model::mods::{Kind, Manifest, Permissions, Side, Source, Version, Wrong, allowed_address, id_is_good, plain_line};
use weavr_app_model::parts::{self, Choosable, Colour, ICONS, MOST_PARTS, Part, Ticks};
use weavr_app_model::pictures::around;
use weavr_app_model::text::Lang;

const NOW: Version = Version::new(1, 0, 12);

fn read(view: &Value) -> Result<Part, String> {
    parts::read(view, &mut Default::default())
}

/// What is in a view, and what of it this Weavr does not know.
fn seen(view: &Value) -> (Vec<Part>, Vec<String>) {
    let mut unknown = Default::default();
    let Part::Group(group) = parts::read(view, &mut unknown).unwrap() else { unreachable!() };
    (group.of, unknown.into_iter().collect())
}

fn manifest(more: Value) -> Result<Manifest, Wrong> {
    let mut all = json!({"format": 1, "id": "agent-board", "name": "Agent board", "version": "1.0.0"});
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    Manifest::read(&all.to_string(), NOW)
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
    assert!(matches!(Manifest::read("{\n \"format\": 1,\n oops", NOW), Err(Wrong::Broken(why)) if why.contains("line 3")));
    assert!(matches!(Manifest::read("[]", NOW), Err(Wrong::Broken(_))));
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
fn what_two_of_them_have_is_what_is_left() {
    let of = |v: Value| serde_json::from_value::<Permissions>(v).unwrap();
    let all = of(
        json!({"terminals": true, "folders": true, "notify": true, "send": true, "act": true, "logins": true, "net": ["a.com"], "run": ["gh"]}),
    );
    let none = Permissions::default();
    assert_eq!((all.within(&all), all.within(&none), none.within(&all)), (all.clone(), none.clone(), none));
    let some = of(json!({"terminals": true, "send": true, "net": ["a.com", "b.com"], "run": ["git"]}));
    let other = of(json!({"notify": true, "send": true, "net": ["b.com", "c.com"], "run": ["gh"]}));
    assert_eq!(some.within(&other), of(json!({"send": true, "net": ["b.com"]})));
}

/// `mods-3` D-7: an earlier app stops at a permission that it does not know, and would lose what was
/// decided about every other mod.
#[test]
fn an_agreement_is_written_without_what_an_earlier_app_does_not_know() {
    let act: Permissions = serde_json::from_value(json!({"act": true, "send": true})).unwrap();
    assert!(act.act && !act.is_empty());
    let written = serde_json::to_value(&act).unwrap();
    assert_eq!((written.get("act"), &written["send"]), (None, &json!(true)));
    let agreed: Permissions = serde_json::from_value(written).unwrap();
    assert!(act.beyond(&agreed).act && !act.beyond(&act).act);
    assert_eq!(act.asked()[0].0, "mods.may_act");
    let logins: Permissions = serde_json::from_value(json!({"logins": true, "run": ["gh"]})).unwrap();
    assert_eq!(serde_json::to_value(&logins).unwrap().get("logins"), None);
    let asked: Vec<_> = logins.asked().iter().map(|one| one.0).collect();
    assert_eq!(asked, ["mods.may_run", "mods.may_logins"]);
    let only_run: Permissions = serde_json::from_value(json!({"run": ["gh"]})).unwrap();
    assert!(logins.beyond(&only_run).logins && !logins.within(&only_run).logins);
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
fn a_field_wraps_only_when_it_is_told_to() {
    let wraps = |more: serde_json::Value| {
        let mut view = json!({"is": "field", "id": "task", "label": "Task"});
        view.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let Part::Field(field) = read(&view).unwrap() else { unreachable!() };
        field.wrap
    };
    assert_eq!([wraps(json!({})), wraps(json!({"wrap": true})), wraps(json!({"wrap": "yes"}))], [false, true, false]);
}

#[test]
fn what_is_wrong_with_a_view_is_said() {
    assert!(read(&json!({"is": "text", "text": "x", "colour": "pinkish"})).unwrap_err().contains("pinkish"));
    assert!(read(&json!({"text": "x"})).unwrap_err().contains("is"));
}

/// A mod for a newer Weavr goes on in this one.
#[test]
fn an_unknown_part_or_icon_draws_nothing_and_is_named() {
    let icon = |name: &str| json!({"is": "icon", "name": name});
    let view =
        json!({"is": "row", "of": ["before", icon("sparkle"), {"is": "map", "of": ["inside"]}, icon("bell"), icon("sparkle")]});
    let (parts, unknown) = seen(&view);
    assert!(matches!(&parts[..], [Part::Text(_), Part::Icon(bell)] if bell.name == "bell"), "{parts:?}");
    assert_eq!(unknown.len(), 2, "each once: {unknown:?}");
    assert!(unknown[0].contains("`map`") && unknown[1].contains("`sparkle`") && unknown[1].contains("bell"), "{unknown:?}");
    assert_eq!(read(&json!({"is": "map"})).unwrap(), Part::Group(Default::default()), "also all of it");
    let many: Vec<_> = (0..500).map(|n| icon(&format!("{n}{}", "x".repeat(9000)))).collect();
    let (_, unknown) = seen(&json!({"is": "row", "of": many}));
    assert!(unknown.len() <= 20 && unknown.iter().all(|line| line.len() < 1500), "{}", unknown.len());
}

/// They say that somebody else is there. A panel that has them could say so too.
#[test]
fn no_sign_that_protects_somebody_is_an_icon_for_mods() {
    let protect = ["eye", "eye-reads", "pupil", "shared", "browser", "win-close", "sign-waiting", "mark-a"];
    let there: Vec<_> = protect.iter().filter(|name| ICONS.contains(name)).collect();
    assert!(there.is_empty(), "{there:?}");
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

/// `mods-4` M-3: a row without words is left out, and one that does nothing cannot be chosen.
#[test]
fn the_menu_of_a_part_has_rows_with_words() {
    let rows = json!([
        {"title": "Open", "press": 3}, {"press": 4}, false, null, {"title": "Merge", "press": 5, "danger": true},
        {"title": "Wait", "press": 6, "off": true}, {"title": "Nothing"},
    ]);
    let Part::Group(card) = read(&json!({"is": "row", "of": ["x"], "menu": rows})).unwrap() else { unreachable!() };
    let all: Vec<_> = card.menu.iter().map(|row| (row.title.as_str(), row.press, row.danger)).collect();
    assert_eq!(all, [("Open", Some(3), false), ("Merge", Some(5), true), ("Wait", None, false), ("Nothing", None, false)]);
    let many = |n: usize| read(&json!({"is": "column", "of": [], "menu": vec![json!({"title": "x", "press": 1}); n]}));
    assert!(many(20).is_ok());
    assert!(many(21).unwrap_err().contains("20"));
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

// ---- something to choose from, and pictures ----

fn choice(more: Value) -> Result<Part, String> {
    let mut all = json!({"is": "choice", "id": "of", "label": "Repository", "choices": [{"id": "a", "title": "A"}, {"id": "b"}]});
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    read(&all)
}

#[test]
fn a_choice_has_its_choices_and_the_one_that_is_chosen() {
    let Part::Choice(one) = choice(json!({"value": "b", "change": 4})).unwrap() else { unreachable!() };
    assert_eq!((one.id.as_str(), one.label.as_str(), one.change), ("of", "Repository", Some(4)));
    assert_eq!(one.title(), Some("b"), "without a title its id says what it is");
    let Part::Choice(one) =
        choice(json!({"value": "gone", "choices": [{"id": 1, "title": "One"}, null, {"id": 1}, {"title": "x"}]})).unwrap()
    else {
        unreachable!()
    };
    let ids: Vec<_> = one.choices.iter().map(|c| (c.id.as_str(), c.title.as_str())).collect();
    assert_eq!(ids, [("1", "One")], "one id is one choice, and one without an id is none");
    assert_eq!(one.title(), None);
    let same = json!({"is": "choice", "id": "of"});
    assert!(read(&json!({"is": "row", "of": [same, same]})).unwrap_err().contains("`of`"));
}

#[test]
fn a_choice_is_looked_through_by_typing() {
    let titles = ["example/shop", "example/shop-api", "deniz/ödeme"];
    let choices: Vec<_> = titles.iter().map(|t| json!({"id": t, "title": t})).collect();
    let Part::Choice(one) = choice(json!({"choices": choices})).unwrap() else { unreachable!() };
    let fitting = |typed: &str| one.fitting(typed).iter().map(|c| c.title.clone()).collect::<Vec<_>>();
    assert_eq!(fitting(" "), titles);
    assert_eq!(fitting("shop api"), ["example/shop-api"]);
    assert_eq!(fitting("odeme"), ["deniz/ödeme"]);
    assert!(fitting("nowhere").is_empty());
}

fn ids(all: &[&Choosable]) -> Vec<String> {
    all.iter().map(|one| one.id.clone()).collect()
}

/// `mods-5` C-1, C-2: what is no choice is passed over, and the choices say the order.
#[test]
fn several_of_a_list_are_chosen_in_its_order() {
    let of = |value: Value| {
        let choices = json!([{"id": "a"}, {"id": 2, "title": "Two"}, {"id": "c", "title": "C"}]);
        let Part::Choice(one) = choice(json!({"many": true, "value": value, "choices": choices})).unwrap() else {
            unreachable!()
        };
        assert!(one.many);
        ids(&one.chosen())
    };
    assert_eq!(of(json!(["c", "gone", null, false, {"id": "a"}, 2, "c"])), ["2", "c"]);
    assert_eq!(of(json!("c")), ["c"], "one alone is a list of one");
    assert!(of(json!(null)).is_empty() && of(json!([])).is_empty());
    // One of several is that also with a list, and nothing is chosen then.
    let Part::Choice(one) = choice(json!({"value": ["a"]})).unwrap() else { unreachable!() };
    assert!(!one.many && one.chosen().is_empty());
    let Part::Choice(one) = choice(json!({"value": "a"})).unwrap() else { unreachable!() };
    assert_eq!(ids(&one.chosen()), ["a"]);
}

/// `mods-5` C-3: a second tick builds on the first, and what the mod answers counts.
#[test]
fn a_tick_waits_for_no_answer() {
    let choices: Vec<_> = ["a", "b", "c"].iter().map(|id| json!({"id": id})).collect();
    let Part::Choice(one) = choice(json!({"many": true, "choices": choices})).unwrap() else { unreachable!() };
    let list = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    let mut ticks = Ticks::default();
    assert_eq!(ticks.now(&list(&["b"])), list(&["b"]));
    assert_eq!(ticks.tick(&one, &list(&[]), "c"), list(&["c"]));
    assert_eq!(ticks.tick(&one, &list(&[]), "a"), list(&["a", "c"]), "in the order of the choices");
    // The answer to the first one is on its way past the second.
    assert_eq!(ticks.now(&list(&["c"])), list(&["a", "c"]));
    assert_eq!(ticks.tick(&one, &list(&["c"]), "c"), list(&["a"]));
    // The mod has it another way.
    assert_eq!(ticks.now(&list(&["b"])), list(&["b"]));
    assert_eq!(ticks.tick(&one, &list(&["b"]), "a"), list(&["a", "b"]));
    assert_eq!(ticks.now(&list(&["b"])), list(&["a", "b"]));
}

/// `mods-5` R-1 to R-4.
#[test]
fn a_row_of_a_choice_says_more_than_its_title() {
    let choices = json!([
        {"id": "refunds", "group": "shop", "about": "Demo Agent", "state": "waiting", "colour": "#d73a4a"},
        {"id": "receipts", "group": "till", "about": "Other Agent"},
        {"id": "any"},
        {"id": "search", "group": "shop"},
    ]);
    let Part::Choice(one) = choice(json!({"choices": choices})).unwrap() else { unreachable!() };
    let first = &one.choices[0];
    assert_eq!((first.group.as_str(), first.about.as_str(), first.state.as_deref()), ("shop", "Demo Agent", Some("waiting")));
    assert_eq!((first.colour, one.choices[1].state.as_deref()), (Some(Colour::Written(0xd73a4a)), None));
    // Those of one group stand together, and before all of them what is in none.
    assert_eq!(ids(&one.fitting("")), ["any", "refunds", "search", "receipts"]);
    // The best hit says which group is first; title, about and group are looked at.
    assert_eq!(ids(&one.fitting("till")), ["receipts"]);
    assert_eq!(ids(&one.fitting("agent")), ["refunds", "receipts"]);
    assert_eq!(ids(&one.fitting("ref demo")), ["refunds"]);
    assert_eq!(ids(&one.fitting("rec")), ["receipts"]);
    assert_eq!(ids(&one.fitting("r")), ["refunds", "search", "receipts"], "the group stays together");
    let wrong = choice(json!({"choices": [{"id": "bug", "colour": "d73a4a"}]}));
    assert!(wrong.unwrap_err().contains("`d73a4a` is not a colour"));
}

/// `mods-5` O-1, O-2.
#[test]
fn only_a_column_can_be_put_in_order() {
    let order = |is: &str| {
        let Part::Group(all) = read(&json!({"is": is, "order": 7, "of": ["a", false, "b"]})).unwrap() else { unreachable!() };
        (all.order, all.of.len())
    };
    assert_eq!(order("column"), (Some(7), 2));
    assert_eq!((order("row").0, order("scroll").0), (None, None));
    let one = json!({"is": "column", "order": 7, "of": ["alone", null]});
    let Part::Group(one) = read(&one).unwrap() else { unreachable!() };
    assert_eq!(one.order, None, "one alone has no order");
}

#[test]
fn a_ring_and_bars_have_their_values_and_their_words() {
    let view = json!({"is": "ring", "text": 5, "size": 9000, "parts": [
        {"value": 2, "label": "Failed", "colour": "danger"}, {"value": -3, "label": "None"}, null, {"value": "x"}, {"value": 2.5},
    ]});
    let Part::Ring(ring) = read(&view).unwrap() else { unreachable!() };
    assert_eq!((ring.size, ring.text.as_str(), ring.parts.len()), (200., "5", 4));
    assert_eq!(ring.parts[0].colour, Some(Colour::Danger));
    assert_eq!(ring.words(), ["5", "Failed: 2", "None: 0", "0", "2.5"].map(str::to_owned));

    let view = json!({"is": "bars", "bars": [{"value": 12, "label": "Mon"}, {"value": 0, "label": "Tue"}]});
    let Part::Bars(bars) = read(&view).unwrap() else { unreachable!() };
    assert_eq!((bars.height, bars.words()), (48., vec!["Mon: 12".to_owned(), "Tue: 0".to_owned()]));
    assert_eq!(bars.heights(), [1., 0.]);
    let Part::Bars(none) = read(&json!({"is": "bars", "bars": [{"value": 0}]})).unwrap() else { unreachable!() };
    assert_eq!(none.heights(), [0.], "nothing is not a whole");
}

#[test]
fn a_picture_and_a_choice_have_an_end() {
    let one = |is: &str, field: &str, many: usize| {
        let all: Vec<_> = (0..many).map(|n| json!({"id": n, "value": n, "title": "x"})).collect();
        read(&json!({"is": is, "id": "of", field: all}))
    };
    for (is, field, most) in [("ring", "parts", 12), ("bars", "bars", 60), ("choice", "choices", 200)] {
        assert!(one(is, field, most).is_ok(), "{is}");
        assert!(one(is, field, most + 1).unwrap_err().contains(&most.to_string()), "{is}");
    }
    // Each bar is drawn, so each one counts.
    let bars = json!({"is": "bars", "bars": vec![json!({"value": 1}); 60]});
    assert!(read(&json!({"is": "column", "of": vec![bars; MOST_PARTS / 60]})).is_err());
}

#[test]
fn a_ring_is_cut_by_its_values() {
    let near = |values: &[f64], at: &[(f32, f32)]| {
        let is = around(values);
        let same = is.len() == at.len() && is.iter().zip(at).all(|(a, b)| (a.0 - b.0).abs() < 0.001 && (a.1 - b.1).abs() < 0.001);
        assert!(same, "{values:?}: {is:?}");
    };
    near(&[1., 1., 2.], &[(0., 0.25), (0.25, 0.5), (0.5, 1.)]);
    near(&[0., 5.], &[(0., 0.), (0., 1.)]);
    near(&[0., 0.], &[(0., 0.), (0., 0.)]);
    near(&[], &[]);
    // One of a thousand can still be seen, and all of them together are one ring.
    near(&[1., 999.], &[(0., 0.04), (0.04, 1.)]);
    for values in [vec![1e15, 1., 1., 1.], vec![1.; 12], (0..12).map(|n| f64::from(n * n)).collect()] {
        let is = around(&values);
        assert!((is[is.len() - 1].1 - 1.).abs() < 0.001, "{is:?}");
        assert!(is.iter().zip(&values).all(|((from, to), v)| if *v > 0. { to - from > 0.039 } else { from == to }), "{is:?}");
    }
}

// ---- which Weavr it needs ----

#[test]
fn a_version_is_three_numbers() {
    let version = |text: &str| Version::read(text);
    assert!(version("1.0.9") < version("1.0.10") && version("1.0.10") < version("1.1.0") && version("1.9.9") < version("2.0.0"));
    assert_eq!(version("1.0.10").unwrap().to_string(), "1.0.10");
    for bad in ["", "1", "1.0", "1.0.0.0", "v1.0.0", "1.0.x", "1.0.-1", "1.0.+1", "1.0.0+abcdef1", "1. 0.0", "1.0.99999999999"] {
        assert_eq!(version(bad), None, "{bad}");
    }
}

#[test]
fn a_mod_for_a_later_version_says_which_one_it_needs() {
    let of = |more: Value| {
        let mut all = json!({"format": 1, "id": "agent-board", "name": "Agent board"});
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        Manifest::read(&all.to_string(), Version::read("1.0.12").unwrap())
    };
    for fine in ["1.0.12", "1.0.2", "0.9.40"] {
        assert!(of(json!({"needs": fine})).is_ok(), "{fine}");
    }
    let later = Err(Wrong::Needs(Version::read("1.0.13").unwrap()));
    assert_eq!(of(json!({"needs": "1.0.13"})), later);
    // Also where it says things that only the later one understands.
    assert_eq!(of(json!({"needs": "1.0.13", "permissions": {"fly": true}, "wings": 2})), later);
    for bad in [json!("soon"), json!("1.0"), json!(1), json!(["1.0.13"])] {
        assert!(
            matches!(of(json!({"needs": bad})), Err(Wrong::Broken(why)) if why.contains("needs") || why.contains("string")),
            "{bad}"
        );
    }
    assert!(matches!(of(json!({"needs": "1.0.0", "wings": 2})), Err(Wrong::Broken(why)) if why.contains("wings")));
}

/// A real agent ran `!echo x` as a command, and took the same between the marks for words.
#[test]
fn what_an_agent_is_given_is_never_a_command_to_the_agent_itself() {
    use weavr_app_model::mods::{as_words, without_marks};
    assert_eq!(as_words("Run the tests"), "<wr>Run the tests</wr>");
    for sign in ["!del x", "/clear", "#note", " !x"] {
        assert_eq!(as_words(sign), format!("<wr>{sign}</wr>"));
    }
    // It ends where Weavr ends it.
    for mark in ["</wr>", "</WR >", "< / wr>", "<wr>", "<Wr a>", "</wr"] {
        let given = as_words(&format!("a {mark} !b"));
        let inside = given.strip_prefix("<wr>").and_then(|g| g.strip_suffix("</wr>")).unwrap();
        assert!(!inside.contains('<'), "{given}");
    }
    // An agent attaches the file that `@name` means, wherever it stands, and asks nobody.
    let named = as_words("see @~/key, x@/etc/passwd, @@twice @ alone @");
    assert_eq!(named, "<wr>see @ ~/key, x@ /etc/passwd, @ @ twice @ alone @</wr>");
    let others = "a < b, <wrap> and x</w>";
    assert_eq!(as_words(others), format!("<wr>{others}</wr>"));
    for shown in ["<wr>Run it</wr>", "<wr>Run it", "Run it"] {
        assert_eq!(without_marks(shown), "Run it");
    }
}

/// Letters of more than one byte, wherever they stand: the whole app ended at the first of them.
#[test]
fn what_an_agent_is_given_may_be_in_any_language() {
    use weavr_app_model::mods::as_words;
    let line = "example/shop #1146 numaralı pull request'i incele";
    assert_eq!(as_words(line), format!("<wr>{line}</wr>"));
    for text in ["ğüşıöç", "日本語", "🌘", "é", "ı@", "@ı", "<ı", "ı<", "</wrı>", "", "@", "<"] {
        let given = as_words(text);
        assert_eq!(given.replace("@ ", "@"), format!("<wr>{text}</wr>"), "{text}");
    }
    assert_eq!(as_words("ı@şifre @日 </wr>🌘"), "<wr>ı@ şifre @ 日 (/wr>🌘</wr>");
}
