//! What can have the keyboard inside a window, and bringing it into sight. In a small window or
//! with large text a window over the terminals scrolls; the toolkit moves the keyboard to parts
//! that are scrolled away without showing them, and nobody should press what they do not see.
use std::cell::RefCell;
use std::collections::HashMap;

use gpui::{App, Bounds, ElementId, FocusHandle, Global, Pixels, ScrollHandle, Stateful, Window, canvas, point, prelude::*, px};

#[derive(Default)]
pub struct Stops {
    handles: RefCell<HashMap<ElementId, FocusHandle>>,
    /// Shown already: from then on the wheel decides what is seen.
    shown: RefCell<Option<FocusHandle>>,
    /// The part of the open window that scrolls.
    pub scroll: ScrollHandle,
}

impl Global for Stops {}

impl Stops {
    /// For a window that was just opened, or a new page in it.
    pub fn to_top(&self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.shown.take();
    }

    /// Up or down by most of what is seen.
    pub fn page(&self, down: bool) {
        let step = self.scroll.bounds().size.height * 0.8;
        let lowest = -self.scroll.max_offset().y;
        let y = self.scroll.offset().y + if down { -step } else { step };
        self.scroll.set_offset(point(px(0.), y.max(lowest).min(px(0.))));
    }

    fn show(&self, handle: &FocusHandle, at: Bounds<Pixels>, window: &Window, cx: &App) {
        if self.shown.borrow().as_ref() == Some(handle) {
            return;
        }
        *self.shown.borrow_mut() = Some(handle.clone());
        let view = self.scroll.bounds();
        // What is beside the scrolled part is always seen.
        if at.center().x < view.left() || at.center().x > view.right() {
            return;
        }
        let room = px(12.);
        let by = if at.bottom() + room > view.bottom() {
            view.bottom() - at.bottom() - room
        } else if at.top() - room < view.top() {
            view.top() - at.top() + room
        } else {
            return;
        };
        let y = (self.scroll.offset().y + by).max(-self.scroll.max_offset().y).min(px(0.));
        self.scroll.set_offset(point(px(0.), y));
        let window = window.window_handle();
        cx.spawn(async move |cx| window.update(cx, |_, window, _| window.refresh())).detach();
    }
}

/// `part` can have the keyboard, in the order in which it is drawn, and is in sight when it has.
pub fn stop(part: Stateful<gpui::Div>, id: ElementId, cx: &App) -> Stateful<gpui::Div> {
    let mut handles = cx.global::<Stops>().handles.borrow_mut();
    let handle = handles.entry(id).or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true)).clone();
    let watched = handle.clone();
    let watch = canvas(
        move |bounds, window, cx| {
            if watched.is_focused(window) {
                cx.global::<Stops>().show(&watched, bounds, window, cx);
            }
        },
        |_, _, _, _| {},
    );
    part.track_focus(&handle).relative().child(watch.absolute().inset_0())
}
