//! `session-20`: work that starts at a set time, on its page.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::overlay::Page;
use weavr_app::ui::shell::Shell;
use weavr_app_model::settings::Settings;
use weavr_client::{JobCame, JobRun, JobView, Request};

fn page(jobs: Vec<JobView>, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(Settings::default(), cx, |fake| fake.jobs = jobs);
    cx.simulate_resize(size(px(1400.), px(1100.)));
    fake.show(cx);
    // Whatever this computer has installed.
    shell.update(cx, |s, _| s.finds = |p| (p.id() == "claude-code").then(|| "claude".into()));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Jobs, window, cx));
    fake.run(cx);
    read_it(cx);
    (fake, shell, cx)
}

fn sees(cx: &mut VisualTestContext, what: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak()).is_some()
}

fn press(what: &str, fake: &mut Fake, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let at = cx.debug_bounds(what.to_owned().leak()).unwrap_or_else(|| panic!("no {what}")).center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    read_it(cx);
}

fn write(shell: &Entity<Shell>, words: [&str; 3], cx: &mut VisualTestContext) {
    shell.update(cx, |s, cx| {
        for (field, words) in s.job_fields().unwrap().iter().zip(words) {
            field.update(cx, |field, cx| field.set(words, cx));
        }
    });
    read_it(cx);
}

/// J-1: what is missing is said, and nothing is sent before it is there.
#[gpui::test]
fn one_is_set_up_with_its_days_and_time(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = page(vec![], cx);
    press("button New", &mut fake, cx);
    write(&shell, ["Sabah özeti", "", "25:00"], cx);
    press("button Save", &mut fake, cx);
    write(&shell, ["Sabah özeti", "", "8.30"], cx);
    press("button Save", &mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::JobSet { .. })), 0);
    write(&shell, ["Sabah özeti", "Değişenleri özetle", "8.30"], cx);
    press("choice Mon", &mut fake, cx);
    press("choice Sun", &mut fake, cx);
    press("button Save", &mut fake, cx);
    let job = fake.jobs[0].clone();
    assert_eq!((job.name.as_str(), job.minute, job.on), ("Sabah özeti", 510, true));
    assert_eq!(job.days, [2, 3, 4, 5, 7]);
    assert_eq!(job.tool, "claude-code");
    assert!(job.cwd.is_absolute(), "{job:?}");
    assert!(sees(cx, "job Sabah özeti") && !sees(cx, "button Save"));
}

/// J-6.
#[gpui::test]
fn one_is_turned_off_started_and_deleted(cx: &mut TestAppContext) {
    let job = JobView {
        id: "1".into(),
        name: "Özet".into(),
        tool: "claude-code".into(),
        task: "x".into(),
        cwd: std::env::temp_dir(),
        days: vec![1],
        minute: 540,
        on: true,
        next_ms: Some(1_798_761_600_000),
        runs: vec![
            JobRun { at_ms: 1_798_000_000_000, came: JobCame::Missed },
            JobRun { at_ms: 1_797_000_000_000, came: JobCame::Started { session_id: session(1, "api", "x").id } },
            JobRun { at_ms: 1_796_000_000_000, came: JobCame::Started { session_id: "ses_gone".into() } },
        ],
        ..JobView::default()
    };
    let (mut fake, _, cx) = page(vec![job], cx);
    assert!(sees(cx, "open Its terminals that are still open: 1"), "the other one is gone");
    press("switch Özet", &mut fake, cx);
    assert!(!fake.jobs[0].on);
    press("button Start now", &mut fake, cx);
    assert_eq!(fake.count(|r| matches!(r, Request::JobRun { .. })), 1);
    press("button Delete", &mut fake, cx);
    assert_eq!(fake.jobs.len(), 1, "first it asks");
    press("button Yes, delete it", &mut fake, cx);
    assert!(fake.jobs.is_empty() && !sees(cx, "job Özet"));
}
