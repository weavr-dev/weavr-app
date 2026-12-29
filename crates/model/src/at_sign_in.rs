//! What the system starts when its owner signs in to the computer (`session-13`). The entry is the
//! system's: here are only its words. Nothing of it is in our settings.

/// Starts the service and ends, without a window.
pub const SERVICE: &str = "--service";
/// The name of the entry on a Mac, and of its file.
pub const LABEL: &str = "dev.weavr.app";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Starts {
    #[default]
    Nothing,
    Service,
    /// The window, and with it the service.
    Window,
    /// There is an entry with our name, and it starts something else, such as a copy that is gone.
    Other,
}

/// What the system has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Found {
    pub starts: Starts,
    /// The person turned it off in the settings of the system, which then starts nothing.
    pub off: bool,
}

/// The words after the program; `None` for what is no entry of ours.
fn arguments(starts: Starts) -> Option<&'static [&'static str]> {
    match starts {
        Starts::Service => Some(&[SERVICE]),
        Starts::Window => Some(&[]),
        Starts::Nothing | Starts::Other => None,
    }
}

/// The line that Windows runs. No path has a quotation mark in it there.
pub fn line(program: &str, starts: Starts) -> Option<String> {
    let rest: String = arguments(starts)?.iter().map(|word| format!(" {word}")).collect();
    Some(format!("\"{program}\"{rest}"))
}

/// A value in what `reg.exe query` writes. Only its names are sure to be readable: a path comes in
/// the letters of the console, which has not all of them.
pub fn value_in<'a>(said: &'a [u8], name: &str) -> Option<&'a [u8]> {
    said.split(|byte| *byte == b'\n').find_map(|line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line).strip_prefix(b"    ")?;
        let (own, rest) = line.split_at_checked(name.len())?;
        let rest = rest.strip_prefix(b"    REG_").filter(|_| own.eq_ignore_ascii_case(name.as_bytes()))?;
        let gap = rest.windows(4).position(|part| part == b"    ")?;
        Some(&rest[gap + 4..])
    })
}

/// Whether this is what Windows notes for a program that a person turned off, in the digits of
/// `reg.exe`. Nobody wrote down how it is meant: 2 and 6 are on, 3 and 7 are off.
pub fn is_off(approval: &[u8]) -> bool {
    let first = approval.get(..2).and_then(|digits| std::str::from_utf8(digits).ok());
    first.and_then(|digits| u8::from_str_radix(digits, 16).ok()).is_some_and(|byte| byte & 1 == 1)
}

const SIGNS: [(&str, &str); 3] = [("&", "&amp;"), ("<", "&lt;"), (">", "&gt;")];

/// The file that a Mac reads when its owner logs in.
pub fn property_list(program: &str, starts: Starts) -> Option<String> {
    let program = SIGNS.iter().fold(program.to_owned(), |text, (sign, word)| text.replace(sign, word));
    let words = std::iter::once(program.as_str()).chain(arguments(starts)?.iter().copied());
    let words: String = words.map(|word| format!("        <string>{word}</string>\n")).collect();
    // Without `AbandonProcessGroup` whatever the program started may end with it, and without
    // `Interactive` everything runs slowed down, as work that nobody waits for.
    Some(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
{words}    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>AbandonProcessGroup</key>
    <true/>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#
    ))
}

/// What such a file starts. One that cannot be read here is somebody else's.
pub fn starts_in(text: &str, program: &str) -> Starts {
    let words = || {
        let (_, rest) = text.split_once("<key>ProgramArguments</key>")?;
        let (list, _) = rest.trim_start().strip_prefix("<array>")?.split_once("</array>")?;
        let plain = |word: &str| SIGNS.iter().rev().fold(word.to_owned(), |text, (sign, word)| text.replace(word, sign));
        let each = list.split("<string>").skip(1).map(|part| part.split_once("</string>").map(|(word, _)| plain(word)));
        each.collect::<Option<Vec<_>>>()
    };
    let words = words().unwrap_or_default();
    match words.split_first() {
        Some((first, rest)) if first == program => {
            let ours = |starts: &Starts| arguments(*starts).is_some_and(|ours| ours == rest);
            [Starts::Service, Starts::Window].into_iter().find(ours).unwrap_or(Starts::Other)
        }
        _ => Starts::Other,
    }
}
