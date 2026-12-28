//! Tells the core that somebody uses this window, so that their phone stays silent about what is
//! before them (`notify-1` N-3). The rule is in `weavr_app_model::here`.
use gpui::{MouseMoveEvent, Window};
use weavr_client::Request;

use super::shell::{Service, Shell, in_front};

/// From this contract on the core wants to know.
pub const WANTS_TO_KNOW: u32 = 20;

impl Shell {
    /// A key, a click or the wheel.
    pub fn note_use(&mut self, window: &Window) {
        let knows = matches!(self.service, Service::Up) && self.look.contract >= WANTS_TO_KNOW;
        if knows && in_front(window) && self.here.used(self.shown.now()) {
            // Nobody waits for the answer. If it is lost, it is said again soon.
            drop(self.link.ask(Request::PersonHere));
        }
    }

    pub fn note_pointer(&mut self, ev: &MouseMoveEvent, window: &Window) {
        if self.here.moved((f32::from(ev.position.x), f32::from(ev.position.y))) {
            self.note_use(window);
        }
    }

    pub fn note_front(&mut self, window: &Window) {
        if self.here.came(in_front(window)) {
            self.note_use(window);
        }
    }
}
