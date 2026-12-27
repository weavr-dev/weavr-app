use std::collections::HashSet;
use weavr_app_model::keymap::{Chord, Command, TABLE, command_for};

fn chord(key: &str, ctrl: bool, shift: bool, alt: bool) -> Chord<'_> {
    Chord { key, ctrl, shift, alt }
}

#[test]
fn every_command_is_in_the_table_and_no_key_is_given_twice() {
    let mut keys = HashSet::new();
    for command in Command::ALL {
        assert!(TABLE.iter().any(|e| e.command == *command), "{command:?} is missing");
    }
    for entry in TABLE {
        for key in entry.keys {
            assert!(keys.insert(*key), "{key} twice");
        }
    }
}

#[test]
fn every_key_of_the_table_gives_its_command() {
    for entry in TABLE {
        for shown in entry.keys {
            let mut c = Chord { key: "", ctrl: false, shift: false, alt: false };
            let mut name = *shown;
            // The key itself may be a plus.
            while let Some((held, rest)) = name.split_once('+').filter(|(held, _)| !held.is_empty()) {
                match held {
                    "Ctrl" => c.ctrl = true,
                    "Shift" => c.shift = true,
                    "Alt" => c.alt = true,
                    other => assert_eq!(other, "Ctrl, Shift or Alt"),
                }
                name = rest;
            }
            let name = name.to_lowercase();
            c.key = &name;
            assert_eq!(command_for(&c, true), Some(entry.command), "{shown}");
        }
    }
}

#[test]
fn what_programs_need_stays_theirs() {
    for key in ["a", "b", "c", "d", "k", "p", "r", "w", "y", "z", "space"] {
        assert_eq!(command_for(&chord(key, true, false, false), true), None, "Ctrl+{key}");
        assert_eq!(command_for(&chord(key, false, false, true), true), None, "Alt+{key}");
        assert_eq!(command_for(&chord(key, false, false, false), true), None, "{key}");
    }
    for key in ["escape", "enter", "tab", "up", "f2", "f10"] {
        assert_eq!(command_for(&chord(key, false, false, false), true), None, "{key}");
    }
}

/// Also on the number pad, whose keys have names of their own on Linux, and on keyboards that have
/// the plus on the key of the equals sign.
#[test]
fn plus_and_minus_with_control_change_the_size_of_the_text() {
    for (keys, command) in [(["+", "=", "add"].as_slice(), Command::LargerText), (&["-", "subtract"], Command::SmallerText)] {
        for key in keys {
            assert_eq!(command_for(&chord(key, true, false, false), true), Some(command), "Ctrl+{key}");
            assert_eq!(command_for(&chord(key, false, false, false), true), None, "{key}");
        }
    }
    // Editors and shells take back a change with it.
    assert_eq!(command_for(&chord("_", true, false, false), true), None);
}

#[test]
fn f1_can_be_given_back_to_the_program() {
    let f1 = chord("f1", false, false, false);
    assert_eq!(command_for(&f1, true), Some(Command::Commands));
    assert_eq!(command_for(&f1, false), None);
    assert_eq!(command_for(&chord("p", true, true, false), false), Some(Command::Commands));
}

#[test]
fn digits_choose_tabs() {
    assert_eq!(command_for(&chord("1", true, false, false), true), Some(Command::GoToTab(0)));
    assert_eq!(command_for(&chord("9", true, false, false), true), Some(Command::GoToTab(8)));
}
