//! How large a person wants text in all programs: Settings, Accessibility, Text size in Windows.
//! Everything the app draws grows with it.

/// 1 is as drawn; Windows offers up to 2.25.
pub fn text_scale() -> f32 {
    // For a look at the window without changing Windows.
    let named = std::env::var("WEAVR_TEXT_SCALE").ok().and_then(|v| v.parse::<f32>().ok());
    sane(named.or_else(of_the_system).unwrap_or(1.))
}

fn sane(scale: f32) -> f32 {
    if scale.is_finite() { scale.clamp(1., 2.25) } else { 1. }
}

#[cfg(windows)]
fn of_the_system() -> Option<f32> {
    let settings = windows::UI::ViewManagement::UISettings::new().ok()?;
    settings.TextScaleFactor().ok().map(|v| v as f32)
}

#[cfg(not(windows))]
fn of_the_system() -> Option<f32> {
    None
}

/// Whether a person switched animations off in Windows: then nothing moves here either.
#[cfg(windows)]
pub fn stands_still() -> bool {
    let settings = windows::UI::ViewManagement::UISettings::new();
    settings.and_then(|s| s.AnimationsEnabled()).is_ok_and(|moves| !moves)
}

#[cfg(not(windows))]
pub fn stands_still() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strange_value_does_not_break_the_window() {
        assert_eq!([sane(1.5), sane(0.), sane(9.), sane(f32::NAN)], [1.5, 1., 2.25, 1.]);
    }
}
