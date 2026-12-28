//! What is different on a Mac, in one place. Everything takes `mac`, so both answers are tested on
//! every computer; the app passes [`MAC`].

pub const MAC: bool = cfg!(target_os = "macos");

/// Where macOS draws its three window buttons, from the left edge, and how high one is.
pub const LIGHTS_LEFT: f32 = 12.;
pub const LIGHT: f32 = 14.;
/// So much at the left of the title bar is theirs.
const LIGHTS: f32 = 82.;

/// How far from the left edge the title bar begins. macOS hides its buttons in full screen.
pub fn bar_left(mac: bool, fullscreen: bool, usual: f32) -> f32 {
    if mac && !fullscreen { LIGHTS } else { usual }
}

/// How far right of a strip this wide the title bar begins: the buttons may be wider than that.
pub fn beside_strip(mac: bool, fullscreen: bool, strip: f32) -> f32 {
    (bar_left(mac, fullscreen, 0.) - strip).max(0.)
}

/// Whether the name of the program fits in the head of a list this wide, behind `left`: beside the sign,
/// the two buttons and what is between them. Cut off it says nothing.
pub fn name_fits(width: f32, left: f32) -> bool {
    const WITH_NAME: f32 = 172.;
    width - left >= WITH_NAME
}

/// Whether a key pressed with Option makes text, as `@` with Q on a Turkish keyboard. Elsewhere Alt
/// is told to the program. Space stays a chord: its text is a blank that no shell understands.
pub fn option_types(mac: bool, key: &str) -> bool {
    mac && key != "space"
}

/// What an arrow does in a line of text when Option or Cmd is held: the key that does it elsewhere,
/// and whether with Ctrl, by a word.
pub fn in_a_line(mac: bool, key: &str, option: bool, cmd: bool) -> (&str, bool) {
    match (key, option, cmd) {
        ("left", false, true) if mac => ("home", false),
        ("right", false, true) if mac => ("end", false),
        ("left" | "right", true, false) if mac => (key, true),
        _ => (key, false),
    }
}

/// What a press in the title bar becomes: macOS leaves moving the window to the app.
#[derive(Debug, Default)]
pub struct BarPress {
    /// The last single press was on an empty place.
    empty: bool,
    /// So is the one that is held, and nothing came of it yet.
    held: bool,
}

impl BarPress {
    /// On a button, a tab or anywhere else in the window.
    pub fn elsewhere(&mut self, clicks: usize) {
        self.held = false;
        self.empty &= clicks > 1;
    }

    /// On an empty place of the bar. `true`: twice, and both times there; after a click on a button
    /// that went away the second press means nothing.
    pub fn on_empty(&mut self, clicks: usize) -> bool {
        let twice = clicks == 2 && self.empty;
        (self.empty, self.held) = (true, !twice);
        twice
    }

    /// A button was let go. The toolkit reports a file that is dragged over the window as a move with
    /// the button held, and no press before it.
    pub fn released(&mut self) {
        self.held = false;
    }

    /// The mouse moved with the button held: whether the window begins to move now. Not at the press,
    /// for then macOS may keep the release, and a click there closes a menu.
    pub fn begins(&mut self) -> bool {
        std::mem::take(&mut self.held)
    }
}
