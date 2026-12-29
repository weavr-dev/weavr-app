//! The icon of the app in the taskbar of Windows and in the Dock of a Mac (`arrange-7`). What it says
//! is decided in `weavr_app_model::taskbar`; this only hands it to the system. Whatever fails there
//! leaves the icon as it is, and nobody is told: it is a hint, and the window says the same.
use raw_window_handle::HasWindowHandle;
use weavr_app_model::taskbar::Look;

#[cfg(any(windows, test))]
mod follow;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(any(windows, test))]
mod picture;
#[cfg(windows)]
mod windows;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Icon {
    pub look: Look,
    /// How many pixels wide the picture with the number is on this screen.
    pub size: u32,
    /// The number in words, for a screen reader.
    pub words: String,
}

/// The icon of one window. It ends with it.
pub struct Taskbar {
    #[cfg(windows)]
    told: std::sync::mpsc::Sender<Icon>,
}

impl Taskbar {
    /// `None` where there is nothing to show it on.
    #[cfg(windows)]
    pub fn of(window: &impl HasWindowHandle) -> Option<Taskbar> {
        let raw_window_handle::RawWindowHandle::Win32(window) = window.window_handle().ok()?.as_raw() else { return None };
        let (told, hears) = std::sync::mpsc::channel();
        let system = windows::Windows::of(window.hwnd.get());
        let follow = move || follow::follow(&hears, follow::LOOK, system);
        std::thread::Builder::new().name("taskbar".into()).spawn(follow).ok()?;
        Some(Taskbar { told })
    }

    #[cfg(target_os = "macos")]
    pub fn of(_: &impl HasWindowHandle) -> Option<Taskbar> {
        Some(Taskbar {})
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn of(_: &impl HasWindowHandle) -> Option<Taskbar> {
        None
    }

    /// Waits for nothing: Windows is told by a thread of its own, and a Mac takes a label at once.
    pub fn show(&self, icon: &Icon) {
        #[cfg(windows)]
        let _ = self.told.send(icon.clone());
        #[cfg(target_os = "macos")]
        mac::show(weavr_app_model::taskbar::label(icon.look.finished).as_deref());
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = icon;
    }
}
