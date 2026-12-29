//! The icon of the app says what the agents do (`arrange-7`). What it says is decided in
//! `weavr_app_model::taskbar`; here is when the system is told: once for each change, and never while
//! something is drawn.
use std::rc::Rc;

use gpui::{Context, SharedString, Window};
use weavr_app_model::taskbar::{self, Look, Wanted};
pub use weavr_app_taskbar::Icon;

use super::shell::{Service, Shell, in_front};
use super::style::{t, tf};

/// Tells the system. It must not wait for it.
pub type Tell = Rc<dyn Fn(&Icon)>;

#[derive(Default)]
pub struct Taskbar {
    /// `None`: there is nothing to tell here.
    pub tell: Option<Tell>,
    told: Icon,
    /// What the title of the window says before the name of the app.
    titled: SharedString,
}

impl Taskbar {
    /// The icon that belongs to this window, where the system has one that can say something.
    pub fn of(window: &Window) -> Taskbar {
        let tell = weavr_app_taskbar::Taskbar::of(window).map(|icon| Rc::new(move |new: &Icon| icon.show(new)) as Tell);
        Taskbar { tell, ..Taskbar::default() }
    }
}

impl Shell {
    /// After whatever may have changed what the agents do, what was looked at, or what is wanted.
    pub fn tell_taskbar(&mut self, window: &mut Window, cx: &Context<Self>) {
        self.tell_title(window, cx);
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
                words: tf(cx, "taskbar.finished", &[("n", &n.to_string())]).to_string(),
            },
        };
        if icon != self.taskbar.told {
            tell(&icon);
            self.taskbar.told = icon;
        }
    }

    /// The title says that somebody is at a terminal here: the system shows it in the taskbar and where
    /// one goes from window to window, also while other windows lie over the sign (WR-UI-10). It gets
    /// no names (`arrange-7` 1.2): who it is says the window itself.
    fn tell_title(&mut self, window: &mut Window, cx: &Context<Self>) {
        let watched = self.guests().iter().any(|guest| guest.since.is_some());
        let titled = if watched { t(cx, "window.watched") } else { SharedString::default() };
        if titled != self.taskbar.titled {
            let title = if watched { format!("{titled} - Weavr") } else { "Weavr".to_owned() };
            window.set_window_title(&title);
            self.taskbar.titled = titled;
        }
    }
}
