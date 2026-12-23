//! What finished while nobody looked is still news after the window was closed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::TestAppContext;
use support::*;
use weavr_app_model::watch::Mark;

#[gpui::test]
fn finished_survives_a_closed_window(cx: &mut TestAppContext) {
    let kept = {
        let (mut fake, _, cx) = at_work(cx);
        for stage in ["working", "idle"] {
            fake.stage(&[(3, stage)]);
            fake.show(cx);
        }
        // Written down at once: the computer may go off.
        fake.kept()
    };
    assert_eq!(kept.unseen, [id(3)]);
    let (mut fake, shell, cx) = window_with(kept, cx);
    two_projects(&mut fake);
    fake.stage(&[(3, "idle"), (1, "idle")]);
    fake.show(cx);
    shell.read_with(cx, |s, _| {
        assert_eq!([s.watch.mark(&id(3)), s.watch.mark(&id(1))], [Some(Mark::Done), None]);
        assert!(s.messages.is_empty());
    });
    assert!(cx.debug_bounds("words 1 finished").is_some());
    shell.update_in(cx, |s, window, cx| s.choose(&id(3), window, cx));
    fake.run(cx);
    fake.stage(&[(3, "idle")]);
    fake.show(cx);
    assert!(fake.kept().unseen.is_empty(), "looked at");
}
