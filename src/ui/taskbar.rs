//! The icon of the app says what the agents do (`arrange-7`). What it says is decided in
//! `weavr_app_model::taskbar`; here is when the system is told: once for each change, and never while
//! something is drawn.
use std::rc::Rc;

use gpui::{Context, Window};
use weavr_app_model::guests::{BETWEEN, Guest};
use weavr_app_model::taskbar::{self, Look, Wanted};
pub use weavr_app_taskbar::Icon;

use super::guests::does;
use super::shell::{Service, Shell, in_front};
use super::style::tf;

/// Tells the system. It must not wait for it.
pub type Tell = Rc<dyn Fn(&Icon)>;

#[derive(Default)]
pub struct Taskbar {
    /// `None`: there is nothing to tell here.
    pub tell: Option<Tell>,
    told: Icon,
    /// Who the title of the window names.
    titled: String,
}

/// The title while nobody is there.
const NAME: &str = "Weavr";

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

    /// The title says who is at a terminal here: the system shows it in the taskbar and where one
    /// goes from window to window, also while other windows lie over the sign (WR-UI-10).
    fn tell_title(&mut self, window: &mut Window, cx: &Context<Self>) {
        let there = |guest: &&Guest| guest.since.is_some();
        let people: Vec<_> = self.guests().iter().filter(there).map(|guest| does(guest, cx)).collect();
        let people = people.join(BETWEEN);
        if people != self.taskbar.titled {
            let title = if people.is_empty() { NAME.to_owned() } else { format!("{people} - {NAME}") };
            window.set_window_title(&title);
            self.taskbar.titled = people;
        }
    }
}
