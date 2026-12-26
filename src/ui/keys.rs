//! Keyboard: what a key press sends to the terminal.
//!
//! Two paths on Windows. A key-down the element handles is turned into bytes here. One it leaves
//! alone becomes text: the platform translates it (dead keys, AltGr, IME) and hands the
//! characters to the element's input handler.
use gpui::{KeyDownEvent, Modifiers};
use weavr_app_model::keymap::{MacCommand, mac_command};
use weavr_app_model::mac::{MAC, option_types};

#[derive(Debug, PartialEq, Eq)]
pub enum Press {
    /// Send these bytes; the key makes no text.
    Bytes(Vec<u8>),
    Copy,
    Paste,
    /// Let the platform turn it into text.
    Text,
}

/// Shift with PageUp (`true`) or PageDown reads what went by, unless the program fills the screen.
pub fn reads_back(ev: &KeyDownEvent) -> Option<bool> {
    let m = &ev.keystroke.modifiers;
    let only_shift = m.shift && !m.control && !m.alt && !m.platform;
    match ev.keystroke.key.as_str() {
        "pageup" if only_shift => Some(true),
        "pagedown" if only_shift => Some(false),
        _ => None,
    }
}

/// What a tool for code takes for a new line of the message. A terminal has no bytes of its own for
/// Shift+Enter; these are the ones of Alt+Enter, which such tools know everywhere.
pub const NEW_LINE: &[u8] = b"\x1b\r";

/// Shift+Enter, and nothing else held.
pub fn is_new_line(ev: &KeyDownEvent) -> bool {
    let m = &ev.keystroke.modifiers;
    ev.keystroke.key == "enter" && m.shift && !m.control && !m.alt && !m.platform
}

/// What Cmd and this key do on a Mac.
pub fn with_cmd(ev: &KeyDownEvent) -> Option<MacCommand> {
    (ev.keystroke.modifiers == Modifiers::command()).then(|| mac_command(MAC, &ev.keystroke.key)).flatten()
}

/// Whether a click opens a web address: Ctrl is held, on a Mac Cmd. There Ctrl makes it a right click.
pub fn opens_links(held: &Modifiers) -> bool {
    if MAC { held.platform } else { held.control }
}

pub fn press(ev: &KeyDownEvent, app_cursor: bool, has_selection: bool) -> Press {
    // AltGr arrives as control+alt with a character of its own: that is text, never a chord.
    if ev.prefer_character_input {
        return Press::Text;
    }
    let k = &ev.keystroke;
    let m = &k.modifiers;
    if m.platform {
        return match with_cmd(ev) {
            Some(MacCommand::Copy) => Press::Copy,
            Some(MacCommand::Paste) => Press::Paste,
            _ => Press::Text,
        };
    }
    let key = k.key.as_str();
    match (m.control, m.shift, m.alt, key) {
        (true, true, false, "c") => return Press::Copy,
        // On a Mac Cmd does these, and Ctrl is the program's: Claude Code takes a picture with Ctrl+V.
        (true, false, false, "c") if has_selection && !MAC => return Press::Copy,
        (true, shift, false, "v") if shift || !MAC => return Press::Paste,
        (false, true, false, "insert") => return Press::Paste,
        _ => {}
    }
    // xterm's modifier parameter: 1 + shift + 2*alt + 4*control.
    let modifier = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.control);
    let csi = |last: char| {
        Press::Bytes(if modifier > 1 {
            format!("\x1b[1;{modifier}{last}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{last}").into_bytes()
        } else {
            format!("\x1b[{last}").into_bytes()
        })
    };
    let tilde = |n: u8| {
        Press::Bytes(if modifier > 1 { format!("\x1b[{n};{modifier}~").into_bytes() } else { format!("\x1b[{n}~").into_bytes() })
    };
    let function = |last: char| {
        Press::Bytes(if modifier > 1 {
            format!("\x1b[1;{modifier}{last}").into_bytes()
        } else {
            format!("\x1bO{last}").into_bytes()
        })
    };
    let escaped = |bytes: &[u8]| {
        let mut out = if m.alt { vec![0x1b] } else { Vec::new() };
        out.extend_from_slice(bytes);
        Press::Bytes(out)
    };
    match key {
        "enter" => return escaped(b"\r"),
        "tab" if m.shift => return Press::Bytes(b"\x1b[Z".to_vec()),
        "tab" => return escaped(b"\t"),
        "backspace" if m.control => return Press::Bytes(vec![0x08]),
        "backspace" => return escaped(b"\x7f"),
        "escape" => return escaped(b"\x1b"),
        "up" => return csi('A'),
        "down" => return csi('B'),
        "right" => return csi('C'),
        "left" => return csi('D'),
        "home" => return csi('H'),
        "end" => return csi('F'),
        "insert" => return tilde(2),
        "delete" => return tilde(3),
        "pageup" => return tilde(5),
        "pagedown" => return tilde(6),
        "f1" => return function('P'),
        "f2" => return function('Q'),
        "f3" => return function('R'),
        "f4" => return function('S'),
        "f5" => return tilde(15),
        "f6" => return tilde(17),
        "f7" => return tilde(18),
        "f8" => return tilde(19),
        "f9" => return tilde(20),
        "f10" => return tilde(21),
        "f11" => return tilde(23),
        "f12" => return tilde(24),
        "space" if m.control => return escaped(b"\0"),
        _ => {}
    }
    if m.control {
        let mut chars = key.chars();
        if let (Some(ch), None) = (chars.next(), chars.next())
            && (ch.is_ascii_alphabetic() || matches!(ch, '[' | '\\' | ']' | '^' | '_'))
        {
            return escaped(&[ch.to_ascii_uppercase() as u8 & 0x1f]);
        }
        // A chord without a control code sends nothing and makes no text either.
        return Press::Bytes(Vec::new());
    }
    if m.alt
        && !option_types(MAC, key)
        && let Some(text) = &k.key_char
    {
        return escaped(text.as_bytes());
    }
    Press::Text
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Keystroke;

    fn down(key: &str, ch: Option<&str>, modifiers: Modifiers, text: bool) -> KeyDownEvent {
        KeyDownEvent {
            keystroke: Keystroke { modifiers, key: key.into(), key_char: ch.map(Into::into) },
            is_held: false,
            prefer_character_input: text,
        }
    }

    #[test]
    fn altgr_characters_stay_text() {
        let altgr = Modifiers { control: true, alt: true, ..Modifiers::default() };
        for (key, ch) in [("q", "@"), ("7", "{"), ("8", "["), ("9", "]"), ("0", "}"), ("*", "\\")] {
            assert_eq!(press(&down(key, Some(ch), altgr, true), false, false), Press::Text);
        }
    }

    #[test]
    fn option_makes_text_on_a_mac_and_alt_a_chord_elsewhere() {
        for (key, ch) in [("q", "@"), ("3", "#"), ("ü", "~"), ("7", "{"), ("-", "|")] {
            let chord = Press::Bytes(format!("\x1b{ch}").into_bytes());
            let expected = if MAC { Press::Text } else { chord };
            assert_eq!(press(&down(key, Some(ch), Modifiers::alt(), false), false, false), expected);
        }
        let left = down("left", None, Modifiers::alt(), false);
        assert_eq!(press(&left, false, false), Press::Bytes(b"\x1b[1;3D".to_vec()));
        assert_eq!(press(&down("enter", Some("\n"), Modifiers::alt(), false), false, false), Press::Bytes(NEW_LINE.to_vec()));
        assert_eq!(press(&down("space", Some(" "), Modifiers::alt(), false), false, false), Press::Bytes(b"\x1b ".to_vec()));
    }

    #[test]
    fn cmd_copies_and_pastes_only_on_a_mac() {
        for (key, there) in [("c", Press::Copy), ("v", Press::Paste)] {
            let expected = if MAC { there } else { Press::Text };
            assert_eq!(press(&down(key, None, Modifiers::command(), false), false, false), expected);
        }
        assert_eq!(press(&down("k", None, Modifiers::command(), false), false, false), Press::Text);
    }

    #[test]
    fn control_c_interrupts_unless_text_is_selected() {
        let c = down("c", None, Modifiers::control(), false);
        assert_eq!(press(&c, false, false), Press::Bytes(vec![3]));
        assert_eq!(press(&c, false, true), if MAC { Press::Bytes(vec![3]) } else { Press::Copy });
    }

    /// What the app keeps for the size of the text never said anything to a program.
    #[test]
    fn control_with_plus_and_minus_was_nobodys_and_with_an_underscore_it_is_the_programs() {
        let with_control = |key| press(&down(key, None, Modifiers::control(), false), false, false);
        for key in ["+", "=", "-"] {
            assert_eq!(with_control(key), Press::Bytes(Vec::new()), "{key}");
        }
        assert_eq!(with_control("_"), Press::Bytes(vec![0x1f]));
    }

    #[test]
    fn control_v_goes_to_the_program_on_a_mac_and_pastes_elsewhere() {
        let v = |modifiers| press(&down("v", None, modifiers, false), false, false);
        assert_eq!(v(Modifiers::control()), if MAC { Press::Bytes(vec![0x16]) } else { Press::Paste });
        assert_eq!(v(Modifiers::control_shift()), Press::Paste);
    }

    #[test]
    fn arrows_follow_the_cursor_mode() {
        let up = down("up", None, Modifiers::default(), false);
        assert_eq!(press(&up, false, false), Press::Bytes(b"\x1b[A".to_vec()));
        assert_eq!(press(&up, true, false), Press::Bytes(b"\x1bOA".to_vec()));
    }

    #[test]
    fn turkish_letters_are_left_to_the_platform() {
        for l in ["ş", "ğ", "ı", "ç", "ö", "ü", "İ"] {
            assert_eq!(press(&down(l, Some(l), Modifiers::default(), false), false, false), Press::Text);
        }
    }
}
