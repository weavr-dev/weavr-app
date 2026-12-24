//! How a design changes the window, and what it cannot take away.
#![allow(clippy::unwrap_used)]
use serde_json::{Value, json};
use weavr_app_model::design::{Design, Side, fit};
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
fn a_design_that_says_nothing_changes_nothing() {
    let d = design(json!({})).unwrap();
    assert_eq!((d.dark, d.light, d.look), (DARK, LIGHT, None));
    assert_eq!((d.column.side, d.panes.gap, d.panes.radius), (Side::Left, 0., 0.));
    assert!(d.panels.is_empty() && d.not_used.is_empty());
    assert_eq!(Design::default().dark, DARK);
}

#[test]
fn what_it_names_is_used() {
    let d = design(json!({
        "look": "dark",
        "colours": {"dark": {"screen": "#101010", "accent": "#ffd479", "ansi": vec!["#cccccc"; 16]}},
        "font": "JetBrains Mono",
        "column": {"side": "right", "width": 300, "shown": false},
        "panes": {"gap": 8, "radius": 10},
        "panels": [{"mod": "agent-board", "side": "bottom", "size": 220}]
    }))
    .unwrap();
    assert_eq!((d.look, d.dark.screen, d.dark.accent, d.dark.ansi[3]), (Some(Look::Dark), 0x101010, 0xFFD479, 0xCCCCCC));
    assert_eq!(d.dark.text, DARK.text, "the rest stays");
    assert_eq!(d.light, LIGHT);
    assert_eq!((d.column.side, d.column.width, d.column.shown), (Side::Right, Some(300), Some(false)));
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
