use weavr_app_model::settings::{Look, Settings};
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

#[test]
fn sizes_are_kept_and_go_back_to_what_they_were() {
    let chosen = Settings { column_width: Some(311), shares_height: Some(140), ..Settings::default() };
    assert_eq!(Settings::read(&chosen.write()), chosen);
    assert_eq!((Settings::default().column_width, Settings::default().shares_height), (None, None));
    assert_eq!(Settings::read(r#"{"column_width": -4}"#).column_width, None);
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
