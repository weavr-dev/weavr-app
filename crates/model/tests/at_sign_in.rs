//! What the system is told to start when its owner signs in (`session-13`): the words of it, and
//! reading them back.
#![allow(clippy::unwrap_used)]
use weavr_app_model::at_sign_in::{Starts, is_off, line, property_list, starts_in, value_in};

const PROGRAM: &str = r"C:\Users\Şule Ağır\Programs\weavr\weavr-app.exe";

#[test]
fn ac_3_a_path_with_spaces_stays_one_word_and_only_the_service_has_an_argument() {
    assert_eq!(line(PROGRAM, Starts::Service).unwrap(), format!("\"{PROGRAM}\" --service"));
    assert_eq!(line(PROGRAM, Starts::Window).unwrap(), format!("\"{PROGRAM}\""));
    assert_eq!((line(PROGRAM, Starts::Nothing), line(PROGRAM, Starts::Other)), (None, None));
}

/// As `reg.exe` writes it on a computer in Turkish: only the names are sure to be readable.
#[test]
fn a_value_is_found_by_its_whole_name() {
    let said = b"\r\nHKEY_CURRENT_USER\\Software\\x\\Run\r\n    Weavr Notes    REG_SZ    a\r\n    Weavr    REG_SZ    \"C:\\\x9eule\\weavr-app.exe\"    REG_SZ    b\r\n\r\n";
    assert_eq!(value_in(said, "Weavr"), Some(&b"\"C:\\\x9eule\\weavr-app.exe\"    REG_SZ    b"[..]));
    assert_eq!(value_in(said, "weavr"), Some(&b"\"C:\\\x9eule\\weavr-app.exe\"    REG_SZ    b"[..]), "names have no case");
    assert_eq!((value_in(said, "Notes"), value_in(b"", "Weavr")), (None, None));
    assert_eq!(value_in(b"    Other    REG_SZ    x    Weavr    REG_SZ    y\r\n", "Weavr"), None);
}

/// What Windows keeps for each program that a person turned off in its settings.
#[test]
fn ac_5_an_odd_first_byte_is_off() {
    for on in ["020000000000000000000000", "060000000000000000000000", "", "zz"] {
        assert!(!is_off(on.as_bytes()), "{on}");
    }
    for off in ["0300000055E2CB4A2B5DDC01", "01000000", "070000000000000000000000"] {
        assert!(is_off(off.as_bytes()), "{off}");
    }
}

#[test]
fn ac_8_what_a_mac_is_told_is_read_back() {
    for program in ["/Users/deniz/.local/bin/weavr-app", "/Users/deniz/A & B <x>/it's \"é\"/weavr-app"] {
        for starts in [Starts::Service, Starts::Window] {
            let text = property_list(program, starts).unwrap();
            assert_eq!(starts_in(&text, program), starts, "{text}");
            assert_eq!(starts_in(&text, "/opt/weavr-app"), Starts::Other);
            // The service goes on when what started it has ended, and nothing starts it over and over.
            for part in [
                "<key>AbandonProcessGroup</key>\n    <true/>",
                "<key>RunAtLoad</key>\n    <true/>",
                "<string>dev.weavr.app</string>",
            ] {
                assert!(text.contains(part), "{part}");
            }
            assert!(!text.contains("KeepAlive"));
        }
        assert_eq!(property_list(program, Starts::Nothing), None);
    }
}

#[test]
fn ac_4_a_list_that_somebody_changed_is_not_taken_for_ours() {
    let program = "/Users/deniz/.local/bin/weavr-app";
    let text = property_list(program, Starts::Service).unwrap();
    for changed in ["", "bplist00", &text.replace("--service", "--other"), &text.replace("ProgramArguments", "Program")] {
        assert_eq!(starts_in(changed, program), Starts::Other, "{changed}");
    }
    // Another order and other spaces are the same.
    assert_eq!(starts_in(&text.replace('\n', " "), program), Starts::Service);
}
