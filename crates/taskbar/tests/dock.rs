//! The label in the Dock of a Mac, read back from the system. It runs on the first thread of the
//! program, without the usual frame of a test; elsewhere there is nothing to see.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use objc2_app_kit::NSApplication;
    #[allow(deprecated)]
    use objc2_foundation::MainThreadMarker;
    use raw_window_handle::{HandleError, HasWindowHandle, WindowHandle};
    use weavr_app_model::taskbar::{Look, Strip};
    use weavr_app_taskbar::{Icon, Taskbar};

    struct NoWindow;
    impl HasWindowHandle for NoWindow {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            Err(HandleError::Unavailable)
        }
    }

    let taskbar = Taskbar::of(&NoWindow);
    let label = || {
        let first = MainThreadMarker::new()?;
        NSApplication::sharedApplication(first).dockTile().badgeLabel().map(|label| label.to_string())
    };
    for (finished, wanted) in [(0, None), (3, Some("3")), (12, Some("9+")), (0, None)] {
        let icon = Icon { look: Look { strip: Strip::Working, finished }, ..Icon::default() };
        if let Some(taskbar) = &taskbar {
            taskbar.show(&icon);
        }
        assert_eq!(label().as_deref(), wanted, "{finished}");
    }
    println!("the label in the Dock is what it was told");
}
