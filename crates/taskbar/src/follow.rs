//! What the thread beside the window does: it shows the newest thing it was told, and shows it again
//! after Windows started its taskbar again, which forgets everything.
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use weavr_app_model::taskbar::Look;

use crate::Icon;

/// How often it looks whether the taskbar is another one, while something is shown on it.
#[cfg(windows)]
pub const LOOK: Duration = Duration::from_secs(5);
/// A new taskbar is there a moment before the buttons on it are.
const AGAIN: u8 = 2;

pub trait System {
    /// Which taskbar there is, if any.
    fn taskbar(&self) -> Option<isize>;
    /// It says nothing about whether that worked: there is nothing to do about it.
    fn show(&self, icon: &Icon);
}

/// Until nobody can tell it anything more.
pub fn follow(told: &Receiver<Icon>, every: Duration, system: impl System) {
    let (mut now, mut on, mut left) = (Icon::default(), None, 0);
    loop {
        let next = if now.look == Look::default() {
            told.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            told.recv_timeout(every)
        };
        let there = match next {
            // What has been told since then counts, and not what came before it.
            Ok(icon) => {
                now = told.try_iter().last().unwrap_or(icon);
                left = 1;
                system.taskbar()
            }
            Err(RecvTimeoutError::Timeout) => {
                let there = system.taskbar();
                if there != on {
                    left = AGAIN;
                }
                there
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        on = there;
        if there.is_some() && left > 0 {
            left -= 1;
            system.show(&now);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::mpsc::{Sender, channel};

    use weavr_app_model::taskbar::Strip;

    use super::*;

    /// Each look at the taskbar goes one on, and may tell something before it answers. After the last
    /// one nobody is there any more.
    struct Made {
        looks: RefCell<Vec<(Option<isize>, Vec<Icon>)>>,
        tell: RefCell<Option<Sender<Icon>>>,
        shown: RefCell<Vec<usize>>,
    }

    impl System for &Made {
        fn taskbar(&self) -> Option<isize> {
            let (there, says) = self.looks.borrow_mut().remove(0);
            for icon in says {
                let _ = self.tell.borrow().as_ref().map(|tell| tell.send(icon));
            }
            if self.looks.borrow().is_empty() {
                self.tell.take();
            }
            there
        }

        fn show(&self, icon: &Icon) {
            self.shown.borrow_mut().push(icon.look.finished);
        }
    }

    fn finished(finished: usize) -> Icon {
        Icon { look: Look { strip: Strip::None, finished }, ..Icon::default() }
    }

    /// The numbers that were shown, one after the other.
    fn shown(first: &[usize], looks: Vec<(Option<isize>, Vec<Icon>)>) -> Vec<usize> {
        let (tell, told) = channel();
        first.iter().for_each(|n| drop(tell.send(finished(*n))));
        let made = Made { looks: looks.into(), tell: Some(tell).into(), shown: RefCell::default() };
        follow(&told, Duration::from_millis(1), &made);
        made.shown.into_inner()
    }

    #[test]
    fn only_the_newest_is_shown_and_that_once() {
        assert_eq!(shown(&[1, 2, 3], vec![(Some(7), vec![]), (Some(7), vec![]), (Some(7), vec![])]), [3]);
        assert_eq!(shown(&[1], vec![(Some(7), vec![finished(4)]), (Some(7), vec![])]), [1, 4]);
    }

    /// The first look at a new one is too early for its buttons.
    #[test]
    fn a_taskbar_that_was_started_again_is_told_twice() {
        let looks = [Some(7), Some(7), None, Some(8), Some(8), Some(8)];
        assert_eq!(shown(&[2], looks.map(|there| (there, vec![])).into()), [2, 2, 2]);
        assert_eq!(shown(&[2], [Some(7), Some(8), Some(8), Some(8)].map(|there| (there, vec![])).into()), [2, 2, 2]);
    }

    #[test]
    fn without_a_taskbar_nothing_is_shown_until_there_is_one() {
        assert_eq!(shown(&[5], vec![(None, vec![]), (None, vec![finished(6)]), (None, vec![]), (Some(7), vec![])]), [6]);
    }

    /// Nothing on the icon can be lost, so nobody looks: this would wait forever if it did.
    #[test]
    fn an_empty_icon_is_shown_once_and_then_left_alone() {
        let (tell, told) = channel();
        let made = Made {
            looks: vec![(Some(7), vec![]), (Some(7), vec![]), (Some(9), vec![])].into(),
            tell: None.into(),
            shown: RefCell::default(),
        };
        [1, 0].iter().for_each(|n| drop(tell.send(finished(*n))));
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            drop(tell);
        });
        follow(&told, Duration::from_millis(1), &made);
        let _ = ends.join();
        assert_eq!((made.shown.into_inner(), made.looks.into_inner().len()), (vec![0], 2));
    }
}
