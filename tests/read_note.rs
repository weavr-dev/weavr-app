//! `conversation-12` 4.4: "Tell that I read" in Settings → Team. The service keeps it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::Shell;
use weavr_client::Request;

const SWITCH: &str = "switch Tell that I read";

fn page(tells: Option<bool>, contract: Option<u32>, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        fake.log_in();
        fake.tells_read = tells;
        if let Some(contract) = contract {
            fake.look.contract = contract;
        }
    });
    cx.simulate_resize(size(px(1300.), px(1400.)));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Team, window, cx));
    fake.run(cx);
    read_it(cx);
    (fake, shell, cx)
}

fn sees(cx: &mut VisualTestContext, what: &'static str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what).is_some()
}

fn press(fake: &mut Fake, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(SWITCH).expect("no switch").center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    read_it(cx);
}

fn sets(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::ReadNotesSet { .. }))
}

/// It shows what the service says, with what it means both ways, and moves only when that took it.
#[gpui::test]
fn the_switch_shows_and_changes_what_the_service_keeps(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = page(Some(true), None, cx);
    let hint = "words Whoever wrote a message then sees when everybody has read it. When this is off, you do not see it of \
                others either.";
    assert!(sees(cx, SWITCH) && sees(cx, hint));
    assert_eq!(shell.read_with(cx, |s, _| s.tells_read), Some(true));
    press(&mut fake, cx);
    assert_eq!((fake.tells_read, shell.read_with(cx, |s, _| s.tells_read)), (Some(false), Some(false)));
    press(&mut fake, cx);
    assert_eq!((fake.tells_read, sets(&fake)), (Some(true), 2));
    fake.refuse_tells_read = Some("read_notes_not_saved");
    press(&mut fake, cx);
    assert_eq!(shell.read_with(cx, |s, _| s.tells_read), Some(true), "refused, so as before");
    let why = "words The choice could not be written down, so nothing changed. Check that the disk has room, then try again.";
    assert!(sees(cx, why));
}

/// A second press while the first is on its way does nothing.
#[gpui::test]
fn one_press_at_a_time(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = page(Some(true), None, cx);
    let at = cx.debug_bounds(SWITCH).expect("no switch").center();
    cx.simulate_click(at, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    assert_eq!((sets(&fake), fake.tells_read), (1, Some(false)));
}

/// A service from before is not even asked; one that locks no messages has no such switch.
#[gpui::test]
fn where_nobody_tells_it_there_is_no_switch(cx: &mut TestAppContext) {
    for (contract, asked) in [(Some(25), 0), (None, 1)] {
        let mut cx = cx.clone();
        let (fake, shell, cx) = page(None, contract, &mut cx);
        assert!(!sees(cx, SWITCH) && shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Team)))));
        assert_eq!(fake.count(|r| matches!(r, Request::ReadNotes)), asked, "{contract:?}");
        assert!(!sees(cx, "words The local service is older than the app. Update it."));
    }
}
