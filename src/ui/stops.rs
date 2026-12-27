//! What can have the keyboard inside a window, and bringing it into sight. In a small window or
//! with large text a window over the terminals scrolls; the toolkit moves the keyboard to parts
//! that are scrolled away without showing them, and nobody should press what they do not see.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, Bounds, Canvas, ElementId, FocusHandle, Global, Pixels, ScrollHandle, Stateful, Window, canvas, point, prelude::*, px,
};

#[derive(Default)]
pub struct Stops {
    handles: RefCell<HashMap<ElementId, FocusHandle>>,
    /// Shown already: from then on the wheel decides what is seen.
    shown: RefCell<Option<FocusHandle>>,
    /// The part of the open window that scrolls.
    pub scroll: ScrollHandle,
    /// The same of what lies over that window, while it does.
    over: RefCell<Option<ScrollHandle>>,
    /// The same of a part beside the terminals, while the keyboard is in it.
    beside: RefCell<Option<ScrollHandle>>,
}

impl Global for Stops {}

impl Stops {
    /// For a window that was just opened, or a new page in it.
    pub fn to_top(&self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.shown.take();
    }

    /// What has the keyboard is brought into sight again: somebody types into it.
    pub fn again(&self) {
        self.shown.take();
    }

    fn handle(&self, id: ElementId, cx: &App) -> FocusHandle {
        let mut handles = self.handles.borrow_mut();
        handles.entry(id).or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true)).clone()
    }

    /// Something with this scrolling part lies over the open window, or nothing does any more.
    pub fn lies_over(&self, scroll: Option<ScrollHandle>) {
        *self.over.borrow_mut() = scroll;
        self.shown.take();
    }

    pub fn stands_beside(&self, scroll: Option<ScrollHandle>) {
        *self.beside.borrow_mut() = scroll;
    }

    /// Whether the part with this id has the keyboard.
    pub fn is_on(&self, id: &'static str, window: &Window) -> bool {
        self.handles.borrow().get(&id.into()).is_some_and(|handle| handle.is_focused(window))
    }

    fn show(&self, handle: &FocusHandle, at: Bounds<Pixels>, inner: Option<&ScrollHandle>, window: &Window, cx: &App) {
        if self.shown.borrow().as_ref() == Some(handle) {
            return;
        }
        *self.shown.borrow_mut() = Some(handle.clone());
        if let Some(inner) = inner {
            bring(inner, at, px(12.), window, cx);
        }
        let (over, beside) = (self.over.borrow(), self.beside.borrow());
        let scroll = over.as_ref().or(beside.as_ref()).unwrap_or(&self.scroll);
        let view = scroll.bounds();
        // What is beside the scrolled part is always seen.
        if at.center().x < view.left() || at.center().x > view.right() {
            return;
        }
        bring(scroll, at, px(12.), window, cx);
    }
}

/// Gives the keyboard to the part with this id, also to one that is only drawn next.
pub fn go_to(id: ElementId, window: &mut Window, cx: &mut App) {
    let stops = cx.global::<Stops>();
    stops.shown.take();
    let handle = stops.handle(id, cx);
    window.focus(&handle, cx);
}

/// Up or down by most of what is seen.
pub fn page(scroll: &ScrollHandle, down: bool) {
    let step = scroll.bounds().size.height * 0.8;
    let y = scroll.offset().y + if down { -step } else { step };
    scroll.set_offset(point(px(0.), y.max(-scroll.max_offset().y).min(px(0.))));
}

/// Scrolls until what is drawn at `at` is seen, with some room around it.
pub fn bring(scroll: &ScrollHandle, at: Bounds<Pixels>, room: Pixels, window: &Window, cx: &App) {
    let view = scroll.bounds();
    let by = if at.bottom() + room > view.bottom() {
        view.bottom() - at.bottom() - room
    } else if at.top() - room < view.top() {
        view.top() - at.top() + room
    } else {
        return;
    };
    let y = (scroll.offset().y + by).max(-scroll.max_offset().y).min(px(0.));
    scroll.set_offset(point(px(0.), y));
    draw_again(window, cx);
}

/// For what is only known once the window was drawn.
pub fn draw_again(window: &Window, cx: &App) {
    let window = window.window_handle();
    cx.spawn(async move |cx| window.update(cx, |_, window, _| window.refresh())).detach();
}

/// Put into a part, it brings that part into sight each time it is drawn.
pub fn into_sight(scroll: ScrollHandle) -> Canvas<()> {
    canvas(move |bounds, window, cx| bring(&scroll, bounds, px(12.), window, cx), |_, _, _, _| {}).absolute().inset_0()
}

/// The same, but only once after something chose it: from then on the wheel decides what is seen.
pub fn into_sight_if(moved: Rc<Cell<bool>>, scroll: ScrollHandle) -> Canvas<()> {
    let bring = move |bounds, window: &mut Window, cx: &mut App| {
        if moved.take() {
            bring(&scroll, bounds, px(12.), window, cx);
        }
    };
    canvas(bring, |_, _, _, _| {}).absolute().inset_0()
}

/// The top of that part goes to the top of what is seen, for so many frames: how far a page can be
/// scrolled is only known once it was drawn.
pub fn to_its_top(frames: Rc<Cell<u8>>, scroll: ScrollHandle) -> Canvas<()> {
    let lead = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        let Some(left) = frames.get().checked_sub(1) else { return };
        frames.set(left);
        let y = scroll.offset().y + scroll.bounds().top() - bounds.top();
        scroll.set_offset(point(px(0.), y.max(-scroll.max_offset().y).min(px(0.))));
        draw_again(window, cx);
    };
    canvas(lead, |_, _, _, _| {}).absolute().inset_0()
}

/// `part` can have the keyboard, in the order in which it is drawn, and is in sight when it has.
pub fn stop(part: Stateful<gpui::Div>, id: ElementId, cx: &App) -> Stateful<gpui::Div> {
    stop_in(part, id, None, cx)
}

/// The same for a part of a list that scrolls by itself, inside the window or beside it.
pub fn stop_in(part: Stateful<gpui::Div>, id: ElementId, list: Option<ScrollHandle>, cx: &App) -> Stateful<gpui::Div> {
    let handle = cx.global::<Stops>().handle(id, cx);
    part.track_focus(&handle).relative().child(watch(handle, list))
}

/// Put into a part, it brings that part into sight when the keyboard comes to `handle`.
pub fn watch(handle: FocusHandle, list: Option<ScrollHandle>) -> Canvas<()> {
    let show = move |bounds, window: &mut Window, cx: &mut App| {
        if handle.is_focused(window) {
            cx.global::<Stops>().show(&handle, bounds, list.as_ref(), window, cx);
        }
    };
    canvas(show, |_, _, _, _| {}).absolute().inset_0()
}
