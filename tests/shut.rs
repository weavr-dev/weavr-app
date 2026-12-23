//! The window that says why Weavr does not open: it says what to do, and goes with a key or a click.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{TestAppContext, VisualTestContext};
use support::*;
use weavr_app::door::Shut;
use weavr_app::ui::shell::style_for;
use weavr_app::ui::shut_view::{ShutView, Words};
use weavr_app_model::settings::Settings;
use weavr_app_model::text::Lang;

fn told(shut: Shut, cx: &mut TestAppContext) -> &mut VisualTestContext {
    let settings = Settings { language: Some(Lang::En), ..Settings::default() };
    cx.update(|cx| cx.set_global(style_for(&settings, cx.window_appearance())));
    let (_, cx) = cx.add_window_view(|window, cx| ShutView::new(&Words::of(&shut), 1., window, cx));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx
}

fn says(cx: &mut VisualTestContext, words: &str) -> bool {
    cx.debug_bounds(format!("words {words}").leak()).is_some()
}

#[gpui::test]
fn a_window_that_hangs_can_be_ended_and_the_terminals_go_on(cx: &mut TestAppContext) {
    let cx = told(Shut::NoAnswer, cx);
    let exe = std::env::consts::EXE_SUFFIX;
    assert!(says(cx, "Weavr is open already, but its window does not answer."));
    assert!(says(
        cx,
        &format!(
            "End weavr-app{exe} in Task Manager, then start Weavr again. Your terminals go on running \
             in the local service: leave weavr-core{exe} as it is."
        )
    ));
    assert!(click(cx, "Close"));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn the_folder_that_cannot_be_written_is_named(cx: &mut TestAppContext) {
    let cx = told(Shut::Folder("C:/state".into(), std::io::ErrorKind::PermissionDenied.into()), cx);
    assert!(says(cx, "Weavr cannot write to its folder.") && says(cx, "C:/state"));
    cx.simulate_keystrokes("escape");
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn enter_closes_it(cx: &mut TestAppContext) {
    let cx = told(Shut::NotAllowed, cx);
    assert!(says(cx, "Weavr is open already, as administrator. So its window cannot be brought to the front from here."));
    cx.simulate_keystrokes("enter");
    assert!(cx.windows().is_empty());
}
