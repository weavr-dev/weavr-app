use weavr_app_model::keymap::{MAC_TABLE, MacCommand, TABLE, mac_command};
use weavr_app_model::mac::{BarPress, LIGHT, LIGHTS_LEFT, bar_left, option_types};

#[test]
fn the_title_bar_makes_room_only_where_macos_draws_its_buttons() {
    // Three buttons and what is between them.
    assert!(bar_left(true, false, 14.) > LIGHTS_LEFT + 3. * LIGHT + 2. * 9.);
    assert_eq!(bar_left(true, true, 14.), 14.);
    assert_eq!([bar_left(false, false, 14.), bar_left(false, true, 12.)], [14., 12.]);
}

#[test]
fn option_makes_text_only_on_a_mac() {
    for key in ["q", "3", "ü", "ş", "."] {
        assert!(option_types(true, key) && !option_types(false, key), "{key}");
    }
    assert!(!option_types(true, "space"));
}

#[test]
fn cmd_means_something_only_on_a_mac() {
    assert_eq!(mac_command(true, "q"), Some(MacCommand::Quit));
    assert_eq!(mac_command(true, "c"), Some(MacCommand::Copy));
    assert_eq!(mac_command(true, "v"), Some(MacCommand::Paste));
    assert_eq!(mac_command(true, "w"), None);
    for (_, keys) in MAC_TABLE {
        let key = keys.trim_start_matches("Cmd+").to_lowercase();
        assert!(mac_command(true, &key).is_some() && mac_command(false, &key).is_none(), "{keys}");
    }
    assert!(TABLE.iter().flat_map(|e| e.keys).all(|keys| !keys.contains("Cmd")));
}

#[test]
fn the_window_moves_only_from_an_empty_place_of_the_bar() {
    let mut press = BarPress::default();
    assert!(!press.begins(), "nothing was pressed");
    assert!(!press.on_empty(1));
    assert!(press.begins() && !press.begins(), "once for each press");
    // Pressed there and let go; then a file is dragged over it.
    press.on_empty(1);
    press.released();
    assert!(!press.begins());
    assert!(press.on_empty(2), "still the second of two");
    // A tab is dragged over it.
    press.on_empty(1);
    press.elsewhere(1);
    assert!(!press.begins());
}

#[test]
fn two_presses_count_only_when_both_were_on_an_empty_place() {
    let mut press = BarPress::default();
    press.on_empty(1);
    assert!(press.on_empty(2) && !press.begins());
    // The button under the first press went away.
    press.elsewhere(1);
    assert!(!press.on_empty(2));
}
