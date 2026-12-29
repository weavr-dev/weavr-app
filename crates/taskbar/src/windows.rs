//! The calls to the taskbar of Windows. The only file of the app with unsafe code (ADR-0027,
//! WR-RS-08); `tests/standards.rs` looks for it everywhere else.
#![allow(unsafe_code)]

use weavr_app_model::taskbar::{Strip, picture};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{ITaskbarList3, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_PAUSED, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, DestroyIcon, FindWindowW, HICON, LR_DEFAULTCOLOR};
use windows::core::{HSTRING, PCWSTR, w};

use crate::Icon;
use crate::follow::System;
use crate::picture::resource;

/// The version of the format that `CreateIconFromResourceEx` asks for. There is no other.
const FORMAT: u32 = 0x0003_0000;

/// The icon of the window with this number.
pub struct Windows(isize);

impl Windows {
    pub fn of(window: isize) -> Windows {
        Windows(window)
    }

    /// From nothing each time: a taskbar that was started again needs an object of its own, and
    /// between two changes, which can be hours apart, this thread owes COM nothing.
    fn tell(&self, icon: &Icon) -> windows::core::Result<()> {
        let window = HWND(self.0 as *mut core::ffi::c_void);
        let _com = Com::begin()?;
        // SAFETY: COM was begun on this thread and ends after `taskbar`, which is dropped first; the
        // object is used on this thread only.
        let taskbar: ITaskbarList3 = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }?;
        // SAFETY: the object is there, and this is the first call to it, as it has to be.
        unsafe { taskbar.HrInit() }?;
        let state = match icon.look.strip {
            Strip::None => TBPF_NOPROGRESS,
            Strip::Working => TBPF_INDETERMINATE,
            Strip::Waiting => TBPF_PAUSED,
        };
        if icon.look.strip == Strip::Waiting {
            // A strip that moved has no length; without this the yellow one would have any.
            // SAFETY: only numbers. Of a window that is gone, or never was one, Windows says so.
            unsafe { taskbar.SetProgressValue(window, 1, 1) }?;
        }
        // SAFETY: as above.
        unsafe { taskbar.SetProgressState(window, state) }?;
        let number = Number::of(icon);
        let words = HSTRING::from(icon.words.as_str());
        let (handle, words) = match &number {
            Some(number) => (number.0, PCWSTR(words.as_ptr())),
            None => (HICON::default(), PCWSTR::null()),
        };
        // SAFETY: the words end with a zero and live until the end of this function, and so does the
        // icon. Windows makes a copy of it for itself.
        unsafe { taskbar.SetOverlayIcon(window, handle, words) }
    }
}

impl System for Windows {
    fn taskbar(&self) -> Option<isize> {
        // SAFETY: a fixed name that ends with a zero, and no title. The answer is only compared.
        let found = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) };
        found.ok().map(|window| window.0 as isize)
    }

    fn show(&self, icon: &Icon) {
        let _ = self.tell(icon);
    }
}

/// COM on this thread, until it is dropped.
struct Com;

impl Com {
    fn begin() -> windows::core::Result<Com> {
        // SAFETY: nothing is handed over. Only where it worked there is a `Com`, whose end is the one
        // that belongs to it.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok().map(|()| Com)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: `begin` worked on this thread: a `Com` stays inside the function that began it.
        unsafe { CoUninitialize() }
    }
}

/// The picture with the number, as long as Windows may read it.
struct Number(HICON);

impl Number {
    /// `None` also if Windows makes no icon of it: then there is no number.
    fn of(icon: &Icon) -> Option<Number> {
        let bytes = resource(&picture(icon.look.finished, icon.size)?, icon.size)?;
        let side = i32::try_from(icon.size).ok()?;
        // SAFETY: `resource` wrote the head and as many bytes as it promises, and the slice carries
        // its length. The pixels are our own, never those of a mod or of a file.
        let made = unsafe { CreateIconFromResourceEx(&bytes, true, FORMAT, side, side, LR_DEFAULTCOLOR) };
        made.ok().map(Number)
    }
}

impl Drop for Number {
    fn drop(&mut self) {
        // SAFETY: made in `of`, which is the only place, and destroyed here alone. Nothing of ours
        // uses it any more, and the taskbar has a copy.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use weavr_app_model::taskbar::Look;

    use super::*;

    fn icon(strip: Strip, finished: usize, size: u32) -> Icon {
        Icon { look: Look { strip, finished }, size, words: "Finished agents".into() }
    }

    #[test]
    fn windows_makes_an_icon_of_every_number_in_every_size() {
        for size in [16, 20, 24, 28, 32, 36, 48] {
            assert!((1..=10).all(|n| Number::of(&icon(Strip::None, n, size)).is_some()), "{size}");
        }
        assert!(Number::of(&icon(Strip::None, 0, 16)).is_none() && Number::of(&icon(Strip::None, 1, 0)).is_none());
    }

    /// A window that is gone, on a computer with a taskbar or without: nothing comes of it.
    #[test]
    fn a_window_that_is_not_there_does_no_harm() {
        for window in [0, -1, 1] {
            for strip in [Strip::Working, Strip::Waiting, Strip::None] {
                Windows::of(window).show(&icon(strip, 3, 16));
            }
        }
        assert_eq!(Windows::of(0).taskbar(), Windows::of(0).taskbar());
    }
}
