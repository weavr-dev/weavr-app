#![allow(clippy::unwrap_used)]
use weavr_app_model::settings::{Look, MOST_WORK, Settings, Strip};
use weavr_app_model::sides::Side;
use weavr_app_model::text::Lang;

#[test]
fn what_was_chosen_is_kept() {
    let not_continued = vec!["ses_1".to_owned()];
    let chosen =
        Settings { look: Look::Light, language: Some(Lang::Tr), text_size: 16, f1: false, not_continued, ..Settings::default() };
    assert_eq!(Settings::read(&chosen.write()), chosen);
}

#[test]
fn pins_and_the_offer_of_the_skill_are_kept() {
    let pinned = vec!["ses_2".to_owned(), "ses_1".to_owned()];
    let chosen = Settings { pinned, offer_skill: false, ..Settings::default() };
    assert_eq!(Settings::read(&chosen.write()), chosen);
    assert!(Settings::read("{}").offer_skill, "also in a file of before");
}

/// `arrange-7` AC-6.
#[test]
fn ac_6_the_icon_says_both_until_somebody_turns_that_off() {
    let before = Settings::read(r#"{"tell_finished": false}"#);
    assert!(before.icon_works && before.icon_finished);
    for (icon_works, icon_finished) in [(true, false), (false, true), (false, false)] {
        let chosen = Settings { icon_works, icon_finished, ..Settings::default() };
        assert_eq!(Settings::read(&chosen.write()), chosen);
    }
}

#[test]
fn sizes_are_kept_and_go_back_to_what_they_were() {
    let chosen = Settings { column_width: Some(311), shares_height: Some(140), ..Settings::default() };
    assert_eq!(Settings::read(&chosen.write()), chosen);
    assert_eq!((Settings::default().column_width, Settings::default().shares_height), (None, None));
    assert_eq!(Settings::read(r#"{"column_width": -4}"#).column_width, None);
}

/// `arrange-1` AC-7. Whoever had hidden the column chose that nothing is seen there.
#[test]
fn ac_7_what_was_chosen_for_the_column_before_stays() {
    let read = |text: &str| {
        let s = Settings::read(text);
        (s.column, s.strip)
    };
    assert_eq!(read(r#"{"column": true}"#), (true, Strip::Icons));
    assert_eq!(read(r#"{"look": "dark"}"#), (true, Strip::Icons));
    assert_eq!(read(r#"{"column": false}"#), (false, Strip::Hidden));
    // Chosen since then.
    assert_eq!(read(r#"{"column": false, "strip": "names"}"#), (false, Strip::Names));
    assert_eq!(read(r#"{"column": false, "strip": "thin"}"#), (false, Strip::Icons));
    assert_eq!(read(r#"{"column": 3, "strip": 4}"#), (true, Strip::Icons));
    for strip in [Strip::Icons, Strip::Names, Strip::Hidden] {
        let chosen = Settings { column: false, strip, ..Settings::default() };
        assert_eq!(Settings::read(&chosen.write()), chosen);
    }
}

/// `arrange-4` AC-3. Whatever is not a side for the list, also the bottom until that is there, is
/// the usual one.
#[test]
fn ac_3_the_side_of_the_list_is_kept() {
    for list_side in [Side::Left, Side::Right] {
        let chosen = Settings { list_side, ..Settings::default() };
        assert_eq!(Settings::read(&chosen.write()), chosen);
    }
    assert_eq!(Settings::read("{}").list_side, Side::Left, "in a file of before");
    for broken in [r#""bottom""#, r#""top""#, r#""Right""#, "7", "null", r#"{"side": "right"}"#] {
        let read = Settings::read(&format!(r#"{{"list_side": {broken}, "column": false, "strip": "names", "text_size": 15}}"#));
        assert_eq!(read, Settings { column: false, strip: Strip::Names, text_size: 15, ..Settings::default() }, "{broken}");
    }
}

/// The release before does not know the side of the list: it reads every other choice.
#[test]
fn ac_3_an_older_app_passes_over_the_side_of_the_list() {
    let chosen = Settings { list_side: Side::Right, column_width: Some(311), look: Look::Light, ..Settings::default() };
    let mut file: serde_json::Value = serde_json::from_str(&chosen.write()).unwrap();
    // A name of its own, and no name of before with a value that is new.
    assert_eq!(file.as_object_mut().unwrap().remove("list_side"), Some("right".into()));
    assert_eq!(Settings::read(&file.to_string()), Settings { list_side: Side::Left, ..chosen });
}

/// The team's messages at a side are there again, open, small or hidden. A place that this app cannot
/// draw, or none at all, is the usual one: over the terminals.
#[test]
fn ac_12_the_place_of_the_messages_is_kept() {
    for (talk_side, talk_small, talk_hidden) in [
        (None, false, false),
        (Some(Side::Left), true, false),
        (Some(Side::Right), false, true),
        (Some(Side::Right), false, false),
    ] {
        let chosen = Settings { talk_side, talk_small, talk_hidden, talk_width: Some(377), ..Settings::default() };
        assert_eq!(Settings::read(&chosen.write()), chosen);
    }
    assert_eq!(Settings::read("{}").talk_side, None, "in a file of before");
    for broken in [r#""bottom""#, r#""top""#, r#""Right""#, "7", "null", r#"{"side": "right"}"#] {
        let read = Settings::read(&format!(r#"{{"talk_side": {broken}, "talk_width": 377, "text_size": 15}}"#));
        assert_eq!(read, Settings { talk_width: Some(377), text_size: 15, ..Settings::default() }, "{broken}");
    }
    for broken in [r#""talk_small": 1"#, r#""talk_hidden": "yes""#, r#""talk_width": -3"#, r#""talk_width": 70000"#] {
        let read = Settings::read(&format!(r#"{{"talk_side": "right", {broken}, "column": false, "strip": "names"}}"#));
        let rest = Settings { column: false, strip: Strip::Names, ..Settings::default() };
        assert_eq!(read, Settings { talk_side: Some(Side::Right), ..rest }, "{broken}");
    }
}

/// The release before reads every other choice.
#[test]
fn ac_12_an_older_app_passes_over_the_place_of_the_messages() {
    let chosen = Settings {
        talk_side: Some(Side::Left),
        talk_small: true,
        talk_hidden: true,
        talk_width: Some(377),
        column_width: Some(311),
        look: Look::Light,
        ..Settings::default()
    };
    let mut file: serde_json::Value = serde_json::from_str(&chosen.write()).unwrap();
    // Names of their own, and no name of before with a value that is new.
    for (name, value) in [("talk_side", r#""left""#), ("talk_small", "true"), ("talk_hidden", "true"), ("talk_width", "377")] {
        assert_eq!(file.as_object_mut().unwrap().remove(name).unwrap().to_string(), value);
    }
    let before = Settings { column_width: Some(311), look: Look::Light, ..Settings::default() };
    assert_eq!(Settings::read(&file.to_string()), before);
}

#[test]
fn a_new_computer_gets_quiet_defaults() {
    let s = Settings::read("");
    assert_eq!(s, Settings::default());
    assert!(s.f1 && s.column && s.tell_waiting && s.tell_questions && !s.tell_finished);
}

#[test]
fn one_broken_value_does_not_lose_the_others() {
    let s = Settings::read(r#"{"look": "purple", "text_size": 15, "language": "tr", "from_a_later_version": 1}"#);
    assert_eq!((s.look, s.text_size, s.language), (Look::System, 15, Some(Lang::Tr)));
    assert_eq!(Settings::read("{broken"), Settings::default());
}

#[test]
fn the_text_size_stays_readable() {
    assert_eq!(Settings::read(r#"{"text_size": 3}"#).text_size, 9);
    let mut s = Settings { text_size: 28, ..Settings::default() };
    s.grow_text(1);
    assert_eq!(s.text_size, 28);
}

/// `arrange-5` AC-9.
#[test]
fn ac_9_what_the_list_shows_is_kept() {
    let usual = |s: &Settings| (s.only_agents, s.only_titles, s.group_work);
    assert_eq!(usual(&Settings::read("{}")), (true, false, Some(3)), "in a file of before");
    let broken = r#"{"only_agents": "no", "only_titles": 1, "group_work": "many", "open_work": 4, "text_size": 15}"#;
    assert_eq!(Settings::read(broken), Settings { text_size: 15, ..Settings::default() });
    for group_work in [None, Some(1), Some(MOST_WORK)] {
        let open_work = vec!["ses_1".to_owned()];
        let chosen = Settings { only_agents: false, only_titles: true, group_work, open_work, ..Settings::default() };
        assert_eq!(Settings::read(&chosen.write()), chosen);
    }
    let read = |n: u8| Settings::read(&format!(r#"{{"group_work": {n}}}"#)).group_work;
    assert_eq!([read(0), read(21)], [Some(1), Some(MOST_WORK)]);
}

/// `marks-1` AC-10: the setting for copied text is gone, and the others beside it count.
#[test]
fn ac_10_settings_with_the_one_for_copied_text_are_read() {
    let read = Settings::read(r#"{"copy_marks": false, "text_size": 15}"#);
    assert_eq!(read, Settings { text_size: 15, ..Settings::default() });
    assert!(!read.write().contains("copy_marks"));
}

/// `session-12` AC-4.
#[test]
fn ac_4_pastes_are_open_until_somebody_turns_that_off() {
    assert!(Settings::read("{}").open_pastes, "in a file of before");
    let off = Settings { open_pastes: false, ..Settings::default() };
    assert_eq!(Settings::read(&off.write()), off);
}

/// `session-14`: what was put away stays away, and what was said once is not said again.
#[test]
fn what_is_kept_about_the_history_bar() {
    let before = Settings::read("{}");
    assert!(before.history_label && !before.history_told);
    let kept = Settings { history_label: false, history_told: true, artifacts_told: true, ..Settings::default() };
    assert_eq!(Settings::read(&kept.write()), kept);
}

/// `adapter-16` D-2.
#[test]
fn how_much_is_used_is_shown_until_somebody_turns_it_off() {
    let before = Settings::read("{}");
    assert!(before.usage_bars && before.usage_asks);
    for (usage_bars, usage_asks) in [(false, true), (true, false)] {
        let kept = Settings { usage_bars, usage_asks, ..Settings::default() };
        assert_eq!(Settings::read(&kept.write()), kept);
    }
}

/// `session-16` C-1.
#[test]
fn agents_are_no_chats_until_somebody_turns_that_on() {
    assert!(!Settings::read("{}").chat_view);
    let on = Settings { chat_view: true, ..Settings::default() };
    assert_eq!(Settings::read(&on.write()), on);
}

/// `adapter-15` AC-11: the counts outlive the app, and a broken one costs no other setting.
#[test]
fn ac_11_how_often_something_was_started_is_kept() {
    let mut kept = Settings::default();
    kept.count_start("copilot");
    kept.count_start("copilot");
    assert_eq!(Settings::read(&kept.write()), kept);
    assert_eq!(kept.started.get("copilot"), Some(&2));
    let broken = Settings::read(r#"{"started": {"copilot": -1}, "text_size": 15}"#);
    assert_eq!(broken, Settings { text_size: 15, ..Settings::default() });
}
