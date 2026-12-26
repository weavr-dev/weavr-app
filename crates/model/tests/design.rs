//! How a design changes the window, and what it cannot take away.
#![allow(clippy::unwrap_used)]
use serde_json::{Value, json};
use weavr_app_model::design::{Design, PANEL_STRIP, Room, Side, dock, fit, strips};
use weavr_app_model::mods::Wrong;
use weavr_app_model::places::LEAST_MAIN;
use weavr_app_model::settings::Look;
use weavr_app_model::theme::{DARK, LIGHT, contrast, unreadable};

fn design(more: Value) -> Result<Design, Wrong> {
    let mut all = json!({"format": 1, "id": "calm", "name": "Calm"});
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    Design::read(&all.to_string())
}

#[test]
fn small_panels_have_a_strip_at_their_side() {
    let (strips_at, left) = strips([true, true], 1000., 700.);
    let strip = |x: f32| Some(Room { x, y: 0., width: PANEL_STRIP, height: 700. });
    assert_eq!(strips_at, [strip(0.), strip(1000. - PANEL_STRIP)]);
    assert_eq!(left, Room { x: PANEL_STRIP, y: 0., width: 1000. - 2. * PANEL_STRIP, height: 700. });
    assert_eq!(strips([false, true], 1000., 700.).0, [None, strip(1000. - PANEL_STRIP)]);
    // The terminals come first.
    assert_eq!(strips([true, false], 500., 700.), ([None, None], Room { x: 0., y: 0., width: 500., height: 700. }));
}

#[test]
fn a_design_that_says_nothing_changes_nothing() {
    let d = design(json!({})).unwrap();
    assert_eq!((d.dark, d.light, d.look), (DARK, LIGHT, None));
    assert_eq!((d.column, d.panes.gap, d.panes.radius), (Default::default(), 0., 0.));
    assert!(d.panels.is_empty() && d.not_used.is_empty());
    assert_eq!(Design::default().dark, DARK);
}

#[test]
fn what_it_names_is_used() {
    let d = design(json!({
        "look": "dark",
        "colours": {"dark": {"screen": "#101010", "accent": "#ffd479", "ansi": vec!["#cccccc"; 16]}},
        "font": "JetBrains Mono",
        "column": {"width": 300, "shown": false},
        "panes": {"gap": 8, "radius": 10},
        "panels": [{"mod": "agent-board", "side": "bottom", "size": 220}]
    }))
    .unwrap();
    assert_eq!((d.look, d.dark.screen, d.dark.accent, d.dark.ansi[3]), (Some(Look::Dark), 0x101010, 0xFFD479, 0xCCCCCC));
    assert_eq!(d.dark.text, DARK.text, "the rest stays");
    assert_eq!(d.light, LIGHT);
    assert_eq!((d.column.width, d.column.shown), (Some(300), Some(false)));
    assert_eq!((d.panes.gap, d.panes.radius, d.font.as_deref()), (8., 10., Some("JetBrains Mono")));
    assert_eq!((d.panels[0].of.as_str(), d.panels[0].size), ("agent-board", Some(220)));
}

#[test]
fn mistakes_are_named() {
    for bad in [
        json!({"colours": {"dark": {"screeen": "#101010"}}}),
        json!({"colours": {"dark": {"screen": "red"}}}),
        json!({"colours": {"dark": {"ansi": ["#000000"]}}}),
        json!({"panels": [{"mod": "../x", "side": "left"}]}),
        json!({"column": {"side": "top"}}),
        json!({"colors": {}}),
    ] {
        assert!(matches!(design(bad.clone()), Err(Wrong::Broken(_))), "{bad}");
    }
    assert_eq!(design(json!({"format": 9})), Err(Wrong::Newer));
}

/// Waiting, failed and the words themselves can be read in every design.
#[test]
fn a_colour_nobody_can_read_is_not_used() {
    let d = design(json!({"colours": {"dark": {"warning": "#0b1a1d", "muted": "#0c1b1e", "accent": "#88ffcc"}}})).unwrap();
    assert_eq!((d.dark.warning, d.dark.muted, d.dark.accent), (DARK.warning, DARK.muted, 0x88FFCC));
    assert_eq!(d.not_used, ["muted", "warning"]);
    // The words of the terminals on a background as light as they are.
    let d = design(json!({"colours": {"dark": {"screen": "#e6f4f1"}}})).unwrap();
    assert!(contrast(d.dark.text, d.dark.screen) >= 4.5);
    assert!(unreadable(&d.dark).is_empty() && d.not_used.contains(&"screen".to_owned()));
}

#[test]
fn our_own_colours_can_be_read() {
    assert!(unreadable(&DARK).is_empty() && unreadable(&LIGHT).is_empty());
}

#[test]
fn the_terminals_keep_their_room() {
    let one = |side, size| (side, size);
    let sizes = |panels: &[_], w, h| fit(panels, w, h);
    assert_eq!(sizes(&[one(Side::Right, 320.)], 1200., 800.), [Some(320.)]);
    // Narrower: the panel gives way first, then it is not there.
    assert_eq!(sizes(&[one(Side::Right, 320.)], LEAST_MAIN + 200., 800.), [Some(200.)]);
    assert_eq!(sizes(&[one(Side::Right, 320.)], LEAST_MAIN + 100., 800.), [None]);
    // The first one named is the more important one.
    assert_eq!(sizes(&[one(Side::Left, 300.), one(Side::Right, 300.)], LEAST_MAIN + 320., 800.), [Some(300.), None]);
    // Above and below: height counts, and width does not.
    assert_eq!(sizes(&[one(Side::Bottom, 200.)], 300., 700.), [Some(200.)]);
    assert_eq!(sizes(&[one(Side::Bottom, 200.)], 300., 280.), [None]);
}

#[test]
fn panels_are_taken_off_the_sides_and_the_terminals_get_the_rest() {
    let room = |x, y, width, height| Room { x, y, width, height };
    let all = [(Side::Bottom, 100.), (Side::Right, 300.), (Side::Left, 200.), (Side::Window, 500.)];
    let (panels, rest) = dock(&all, 1400., 800.);
    assert_eq!(panels[0], Some(room(0., 700., 1400., 100.)));
    assert_eq!(panels[1], Some(room(1100., 0., 300., 700.)));
    assert_eq!(panels[2], Some(room(0., 0., 200., 700.)));
    assert_eq!(panels[3], None);
    assert_eq!(rest, room(200., 0., 900., 700.));
    // Two on one side stand beside each other, the first one outside.
    let (panels, rest) = dock(&[(Side::Right, 300.), (Side::Right, 200.)], 1400., 800.);
    assert_eq!((panels[0], panels[1]), (Some(room(1100., 0., 300., 800.)), Some(room(900., 0., 200., 800.))));
    assert_eq!(rest, room(0., 0., 900., 800.));
    // Without room for a panel the terminals keep all of it.
    assert_eq!(dock(&[(Side::Right, 300.)], 500., 800.), (vec![None], room(0., 0., 500., 800.)));
}
