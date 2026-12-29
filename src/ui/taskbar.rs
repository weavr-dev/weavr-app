//! The icon of the app says what the agents do (`arrange-7`). What it says is decided in
//! `weavr_app_model::taskbar`; here is when the system is told: once for each change, and never while
//! something is drawn.
use std::rc::Rc;

use gpui::{Context, SharedString, Window};
use weavr_app_model::taskbar::{self, Look, Wanted};

use super::shell::{Service, Shell, in_front};
use super::style::tf;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Icon {
    pub look: Look,
    /// How many pixels wide the picture with the number is on this screen.
    pub size: u32,
    /// The number in words, for a screen reader.
    pub words: SharedString,
}

/// Tells the system. It must not wait for it.
pub type Tell = Rc<dyn Fn(&Icon)>;

#[derive(Default)]
pub struct Taskbar {
    /// `None`: there is nothing to tell here.
    pub tell: Option<Tell>,
    told: Icon,
}

impl Shell {
    /// After whatever may have changed what the agents do, what was looked at, or what is wanted.
    pub fn tell_taskbar(&mut self, window: &Window, cx: &Context<Self>) {
        let Some(tell) = self.taskbar.tell.clone() else { return };
        let wanted = Wanted { working: self.settings.icon_works, finished: self.settings.icon_finished };
        // Nobody knows what goes on behind a service that does not answer.
        let look = match self.service {
            Service::Up => taskbar::look(self.terminals.iter().map(|t| t.mark), in_front(window), wanted),
            _ => Look::default(),
        };
        let icon = match look.finished {
            0 => Icon { look, ..Icon::default() },
            n => Icon {
                look,
                size: (16. * window.scale_factor()).round() as u32,
                words: tf(cx, "taskbar.finished", &[("n", &n.to_string())]),
            },
        };
        if icon != self.taskbar.told {
            tell(&icon);
            self.taskbar.told = icon;
        }
    }
}
