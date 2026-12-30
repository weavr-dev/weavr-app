use weavr_app_model::keymap::{Command, MAC_TABLE, MacCommand, Side, TABLE, mac_command};
use weavr_app_model::mac::{BarPress, LIGHT, LIGHTS_LEFT, bar_left, beside_strip, in_a_line, name_fits, option_types};

#[test]
fn the_title_bar_makes_room_only_where_macos_draws_its_buttons() {
    // Three buttons and what is between them.
    assert!(bar_left(true, false, 14.) > LIGHTS_LEFT + 3. * LIGHT + 2. * 9.);
    assert_eq!(bar_left(true, true, 14.), 14.);
    assert_eq!([bar_left(false, false, 14.), bar_left(false, true, 12.)], [14., 12.]);
}

/// The buttons are wider than a strip: the bar beside it begins after them.
#[test]
fn nothing_lies_under_the_buttons_beside_a_strip() {
    assert_eq!(beside_strip(true, false, 46.) + 46., bar_left(true, false, 0.));
    assert_eq!(beside_strip(true, false, 112.), 0.);
    // With the list at the right nothing stands below them.
    assert_eq!(beside_strip(true, false, 0.), bar_left(true, false, 0.));
    assert_eq!([beside_strip(true, true, 46.), beside_strip(false, false, 46.)], [0., 0.]);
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
    assert_eq!(mac_command(true, "h"), Some(MacCommand::Hide));
    assert_eq!(mac_command(true, "m"), Some(MacCommand::Minimise));
    assert_eq!(mac_command(true, "c"), Some(MacCommand::Copy));
    assert_eq!(mac_command(true, "v"), Some(MacCommand::Paste));
    for (key, command) in [
        ("t", Command::NewShellTab),
        ("w", Command::CloseTab),
        ("n", Command::NewTerminal),
        ("o", Command::OpenProject),
        ("d", Command::SplitRight),
        ("b", Command::ToggleColumn),
        ("p", Command::Commands),
        ("1", Command::GoToTab(0)),
        ("9", Command::GoToTab(8)),
        ("f", Command::Find),
        (",", Command::Settings),
        ("+", Command::LargerText),
        ("=", Command::LargerText),
        ("-", Command::SmallerText),
    ] {
        assert_eq!(mac_command(true, key), Some(MacCommand::Run(command)), "{key}");
    }
    assert_eq!(mac_command(true, "k"), None);
    for (_, keys) in MAC_TABLE {
        let key = keys.trim_start_matches("Cmd+").to_lowercase();
        assert!(mac_command(true, &key).is_some() && mac_command(false, &key).is_none(), "{keys}");
    }
    assert!(TABLE.iter().flat_map(|e| e.keys).all(|keys| !keys.contains("Cmd")));
}

#[test]
fn a_mac_shows_the_keys_with_cmd_and_others_what_they_did() {
    for (command, mac, elsewhere) in [
        (Command::NewShellTab, "Cmd+T", "Ctrl+Shift+T"),
        (Command::CloseTab, "Cmd+W", ""),
        (Command::Find, "Cmd+F", "Ctrl+Shift+F"),
        (Command::ToggleColumn, "Cmd+B", "Ctrl+Shift+B"),
        (Command::Commands, "Cmd+P", "F1"),
        (Command::GoToTab(2), "Cmd+3", "Ctrl+3"),
        (Command::Settings, "Cmd+,", "Ctrl+,"),
        (Command::Copy, "Cmd+C", "Ctrl+Shift+C"),
        (Command::Paste, "Cmd+V", "Ctrl+Shift+V"),
        (Command::LargerText, "Cmd++", "Ctrl++"),
        (Command::SmallerText, "Cmd+-", "Ctrl+-"),
        (Command::ClosePane, "Ctrl+Shift+W", "Ctrl+Shift+W"),
        (Command::Focus(Side::Left), "Ctrl+Alt+←", "Ctrl+Alt+←"),
    ] {
        assert_eq!((command.shortcut_on(true), command.shortcut_on(false)), (mac.into(), elsewhere.into()), "{command:?}");
    }
    // The old keys work on.
    assert_eq!(Command::NewShellTab.keys(true), ["Cmd+T", "Ctrl+Shift+T"]);
    for entry in TABLE {
        assert_eq!(entry.command.keys(false), entry.keys);
    }
}

#[test]
fn no_key_is_given_twice_with_cmd() {
    let keys: std::collections::HashSet<_> = MAC_TABLE.iter().map(|(_, keys)| keys).collect();
    assert_eq!(keys.len(), MAC_TABLE.len());
}

/// `true`: as Ctrl does it elsewhere, by a word.
#[test]
fn option_goes_by_words_and_cmd_to_the_end_of_the_line_only_on_a_mac() {
    for (key, end) in [("left", "home"), ("right", "end")] {
        assert_eq!(in_a_line(true, key, true, false), (key, true));
        assert_eq!(in_a_line(true, key, false, true), (end, false));
        assert_eq!(in_a_line(true, key, false, false), (key, false));
        for (option, cmd) in [(true, false), (false, true)] {
            assert_eq!(in_a_line(false, key, option, cmd), (key, false));
        }
    }
    assert_eq!(in_a_line(true, "a", false, true), ("a", false));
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

/// It was cut to "Wea" there, between the window's buttons and those of the list.
#[test]
fn the_name_stands_whole_or_not_at_all() {
    assert!(name_fits(232., 14.), "as wide as the list is at first, elsewhere");
    assert!(!name_fits(232., bar_left(true, false, 14.)));
    assert!(name_fits(232., bar_left(true, true, 14.)), "a full screen has no buttons");
    assert!(name_fits(300., bar_left(true, false, 14.)), "a wider list has room");
}
