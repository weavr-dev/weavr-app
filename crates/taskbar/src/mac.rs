//! The label of the icon in the Dock.
use objc2_app_kit::NSApplication;
// It moved to `objc2`, which this package does not name for one word.
#[allow(deprecated)]
use objc2_foundation::MainThreadMarker;
use objc2_foundation::NSString;

/// Nothing happens on another thread than the first: a Mac does not allow it.
pub fn show(label: Option<&str>) {
    let Some(first) = MainThreadMarker::new() else { return };
    let label = label.map(NSString::from_str);
    NSApplication::sharedApplication(first).dockTile().setBadgeLabel(label.as_deref());
}
