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

/// Whether a key pressed with Option makes text, as `@` with Q on a Turkish keyboard. Elsewhere Alt
/// is told to the program. Space stays a chord: its text is a blank that no shell understands.
pub fn option_types(mac: bool, key: &str) -> bool {
    mac && key != "space"
}
