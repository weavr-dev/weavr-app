//! The colours of the app by what they are for. Terminals use `screen`, `text` and `ansi`;
//! colours a program names itself are left alone. `tests/theme.rs` checks what can be read.

use crate::marks::Kind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub name: &'static str,
    pub dark: bool,
    /// Behind terminals.
    pub screen: u32,
    /// Behind the column, the title bar and pane headers.
    pub base: u32,
    /// Behind panels, cards and windows inside the window.
    pub raised: u32,
    /// Behind what the pointer is on, and the chosen one of a few words.
    pub select: u32,
    /// Behind the terminal in front in the column: seen at a glance.
    pub chosen: u32,
    /// Behind the tabs that are not in front; the one in front has `screen`.
    pub tab: u32,
    /// Decorative lines; nothing depends on seeing them.
    pub line: u32,
    /// Outlines of fields and buttons.
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub working: u32,
    pub warning: u32,
    pub danger: u32,
    /// Words on `accent`, `warning` and `danger`.
    pub on_fill: u32,
    /// The logo's two ribbons.
    pub ribbon: (u32, u32),
    pub ansi: [u32; 16],
}

pub const DARK: Theme = Theme {
    name: "dark",
    dark: true,
    screen: 0x081315,
    base: 0x0B1A1D,
    raised: 0x12292D,
    select: 0x164043,
    chosen: 0x1A5552,
    tab: 0x12292D,
    line: 0x1C363A,
    border: 0x568288,
    text: 0xE6F4F1,
    muted: 0x8FB0AE,
    accent: 0x5CF2C2,
    working: 0x00D8DA,
    warning: 0xFFC46B,
    danger: 0xFF8A80,
    on_fill: 0x06201B,
    ribbon: (0x5CF2C2, 0x00D8DA),
    ansi: [
        0x1B2B2F, 0xFF8A93, 0x7CE8B5, 0xFFC46B, 0x7DB8FF, 0xD3A6F5, 0x59D8E6, 0xCFE3E0, //
        0x7C9A9D, 0xFFA3AA, 0x9DF5CF, 0xFFD891, 0xA6CFFF, 0xE2C2FA, 0x8BECF5, 0xFFFFFF,
    ],
};

pub const LIGHT: Theme = Theme {
    name: "light",
    dark: false,
    screen: 0xFDFFFE,
    base: 0xF0F6F4,
    raised: 0xFFFFFF,
    select: 0xC9E7DF,
    chosen: 0xB4E3D6,
    tab: 0xDFEAE7,
    line: 0xD3E1DD,
    border: 0x6F938B,
    text: 0x10302C,
    muted: 0x48635F,
    accent: 0x006B5E,
    working: 0x00666E,
    warning: 0x8A4B00,
    danger: 0xB42318,
    on_fill: 0xFFFFFF,
    ribbon: (0x00A88C, 0x007C86),
    ansi: [
        0x10302C, 0xB42318, 0x0B6B3A, 0x7A5200, 0x1B5FB8, 0x7B3BA8, 0x00666E, 0xD3E1DD, //
        0x5B7370, 0x9E1B12, 0x085A30, 0x6A4700, 0x174F9C, 0x6A2F94, 0x00565D, 0xF0F6F4,
    ],
};

/// How much of the accent lies on text that is chosen in a message. What is written there has the
/// colour of the text.
pub const PICKED: f32 = 0.3;

impl Theme {
    /// A colour by its name in the file of a design.
    pub fn colour_mut(&mut self, name: &str) -> Option<&mut u32> {
        Some(match name {
            "screen" => &mut self.screen,
            "base" => &mut self.base,
            "raised" => &mut self.raised,
            "select" => &mut self.select,
            "chosen" => &mut self.chosen,
            "tab" => &mut self.tab,
            "line" => &mut self.line,
            "border" => &mut self.border,
            "text" => &mut self.text,
            "muted" => &mut self.muted,
            "accent" => &mut self.accent,
            "working" => &mut self.working,
            "warning" => &mut self.warning,
            "danger" => &mut self.danger,
            "on-fill" => &mut self.on_fill,
            _ => return None,
        })
    }

    /// The circle of a person and the letter in it. The same name has the same colour everywhere,
    /// and the letter can be read whatever the colours of a design are. Red stays for what failed.
    pub fn circle(&self, name: &str) -> (u32, u32) {
        let hash = name.to_lowercase().bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
        let colour = self.ansi[2 + (hash ^ (hash >> 16)) as usize % 5];
        let ground = mix(self.raised, colour, 0.18);
        let best = if contrast(0, ground) > contrast(0xFFFFFF, ground) { 0 } else { 0xFFFFFF };
        (ground, if contrast(colour, ground) >= 4.5 { colour } else { best })
    }

    /// Behind a message that names oneself, and behind the name in it.
    pub fn called(&self) -> (u32, u32) {
        (mix(self.raised, self.accent, 0.08), mix(self.raised, self.accent, 0.25))
    }

    /// Behind what this person wrote: as much of the accent as all that stands on it can bear. Where no
    /// mix can be read well enough, it is the ground of what is chosen, which every design is held to.
    pub fn own_message(&self) -> u32 {
        let words = [self.text, self.muted, self.accent, self.warning, self.danger];
        let grounds = [0.26, 0.22, 0.18, 0.14].map(|much| mix(self.raised, self.accent, much));
        let can_be_read = |ground: &u32| words.iter().all(|word| contrast(*word, *ground) >= 4.5);
        grounds.into_iter().find(can_be_read).unwrap_or(self.select)
    }

    /// The mark of a place beside a terminal, on `screen`. Its shape says the same.
    pub fn mark(&self, kind: Kind) -> u32 {
        match kind {
            Kind::Prompt => self.accent,
            Kind::Pin => self.warning,
        }
    }

    /// A colour of the 256 a program can name by number.
    pub fn indexed(&self, i: u8) -> u32 {
        match i {
            0..=15 => self.ansi[usize::from(i)],
            16..=231 => {
                let i = u32::from(i) - 16;
                let level = |n: u32| if n == 0 { 0 } else { 55 + n * 40 };
                (level(i / 36) << 16) | (level(i / 6 % 6) << 8) | level(i % 6)
            }
            232.. => (8 + (u32::from(i) - 232) * 10) * 0x01_0101,
        }
    }
}

/// `over` laid on `under`, so much of it.
fn mix(under: u32, over: u32, much: f64) -> u32 {
    let part = |shift: u32| {
        let (a, b) = (f64::from((under >> shift) & 0xFF), f64::from((over >> shift) & 0xFF));
        ((a + (b - a) * much).round() as u32) << shift
    };
    part(16) | part(8) | part(0)
}

fn luminance(rgb: u32) -> f64 {
    let part = |shift: u32, weight: f64| {
        let c = f64::from((rgb >> shift) & 0xFF) / 255.0;
        weight * if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    part(16, 0.2126) + part(8, 0.7152) + part(0, 0.0722)
}

/// The contrast of two colours, 1 to 21 (WCAG).
pub fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// What cannot be read or seen, as the names of a colour and of the one behind it. The rules are
/// those our own colours keep (`tests/theme.rs`).
pub fn unreadable(t: &Theme) -> Vec<(&'static str, &'static str)> {
    let backs = [("screen", t.screen), ("base", t.base), ("raised", t.raised), ("select", t.select)];
    let words = [
        ("text", t.text),
        ("muted", t.muted),
        ("accent", t.accent),
        ("working", t.working),
        ("warning", t.warning),
        ("danger", t.danger),
    ];
    let mut pairs = Vec::new();
    for word in words {
        pairs.extend(backs.iter().map(|back| (word, *back, 4.5)));
    }
    let chosen = ("chosen", t.chosen);
    pairs.extend([words[0], words[2], words[3], words[4]].map(|word| (word, chosen, 4.5)));
    pairs.push((words[1], ("tab", t.tab), 4.5));
    pairs.extend([words[2], words[4], words[5]].map(|fill| (("on-fill", t.on_fill), fill, 4.5)));
    pairs.extend(backs[..3].iter().map(|back| (("border", t.border), *back, 3.)));
    // Black and white, and their bright ones, are used as backgrounds.
    let named = t.ansi.iter().enumerate().filter(|(i, _)| !matches!(i, 0 | 7 | 8 | 15));
    pairs.extend(named.map(|(_, colour)| (("ansi", *colour), backs[0], 3.)));
    let wrong = pairs.into_iter().filter(|(word, back, least)| contrast(word.1, back.1) < *least);
    wrong.map(|(word, back, _)| (word.0, back.0)).collect()
}
