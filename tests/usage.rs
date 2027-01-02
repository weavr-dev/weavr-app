//! How much of the accounts is used (`adapter-16`): the page of the settings and the bars below the
//! list of terminals.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use support::*;
use weavr_app::ui::overlay::{Overlay, Page};
use weavr_app::ui::shell::{Shell, now_ms};
use weavr_app_model::settings::Settings;
use weavr_app_model::text::Lang;
use weavr_client::{DayTokens, EntryTokens, ModelTokens, Reading, Request, TokenCounts, ToolUsage, UsageLook, Worked};
use weavr_types::{Tokens, UsageLimit};

const MINUTE: i64 = 60_000;

fn limit(window_mins: u32, used_percent: u8, renews_in: i64) -> UsageLimit {
    // Half a minute more, so that a slow test still reads the same number.
    let renews_at_ms = Some(now_ms() + renews_in * MINUTE + MINUTE / 2);
    UsageLimit { window_mins: Some(window_mins), about: None, used_percent, renews_at_ms }
}

fn tool(name: &str, limits: Vec<UsageLimit>) -> ToolUsage {
    let read_at_ms = (!limits.is_empty()).then(now_ms);
    ToolUsage { tool: name.to_lowercase(), name: name.into(), says: true, limits, read_at_ms, trouble: None }
}

fn codex() -> ToolUsage {
    tool("Codex", vec![limit(300, 86, 35), limit(10_080, 32, 3 * 1440 + 65)])
}

fn runs(fake: &mut Fake, agents: &[&str]) {
    let stages: Vec<(u8, &str)> = (1..).zip(agents).map(|(n, _)| (n, "idle")).collect();
    fake.stage(&stages);
    for (stage, agent) in fake.look.agents.as_mut().unwrap().iter_mut().zip(agents) {
        (stage.agent, stage.name) = (agent.to_lowercase(), (*agent).into());
    }
}

/// A window in which Codex runs, which says so much.
fn with(settings: Settings, tools: Vec<ToolUsage>, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = at_work_with(settings, cx, |fake| {
        fake.usage = tools;
        runs(fake, &["Codex"]);
    });
    cx.simulate_resize(size(px(1400.), px(850.)));
    fake.show(cx);
    (fake, shell, cx)
}

fn asked(fake: &Fake) -> usize {
    fake.count(|r| matches!(r, Request::Usage { look: UsageLook::Running }))
}

fn sees(cx: &mut VisualTestContext, what: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(what.to_owned().leak()).is_some()
}

fn later(fake: &mut Fake, shell: &Entity<Shell>, minutes: i64, cx: &mut VisualTestContext) {
    shell.update(cx, |s, _| s.usage.asked_ms -= minutes * MINUTE);
    fake.show(cx);
}

/// `arrange-9`, R-8, R-9, AC-5: one sign, a ring for each, and a card that says all of them.
#[gpui::test]
fn the_fullest_limits_are_one_sign_in_the_bar(cx: &mut TestAppContext) {
    let silent = ToolUsage { says: false, ..tool("GitHub Copilot", vec![]) };
    let agy = tool("Antigravity", vec![limit(300, 0, 200), limit(10_080, 8, 5000)]);
    let (mut fake, shell, cx) = with(Settings::default(), vec![agy, codex(), silent], cx);
    let sign = "rings Antigravity 8 Codex 86 warns";
    assert!(sees(cx, sign) && !sees(cx, "card of rings"));
    let (rings, foot) = (cx.debug_bounds(sign).unwrap(), cx.debug_bounds("foot settings").unwrap());
    assert!(rings.right() <= px(40.) && rings.bottom() <= foot.top());
    cx.simulate_mouse_move(rings.center(), None, Modifiers::default());
    assert!(sees(cx, "card of rings") && sees(cx, "ring of Codex") && sees(cx, "ring of Antigravity"));
    for words in ["words 86%", "words 32%", "words 5 hours", "words full again in 35 min"] {
        assert!(sees(cx, words), "{words}");
    }
    assert!(cx.debug_bounds("card of rings").unwrap().left() > px(40.));
    cx.simulate_mouse_move(gpui::point(px(900.), px(300.)), None, Modifiers::default());
    assert!(!sees(cx, "card of rings"));
    cx.simulate_click(rings.center(), Modifiers::default());
    fake.run(cx);
    assert!(shell.read_with(cx, |s, _| matches!(s.overlay, Some(Overlay::Settings(Page::Usage)))));
    // It stands in the same place whether the list is open or not.
    shell.update_in(cx, |s, window, cx| s.close_overlay(window, cx));
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.column = false));
    assert!(sees(cx, sign));
    assert_eq!(cx.debug_bounds(sign).unwrap(), rings);
}

/// U-6: from 80 % on it is a warning, and one that began anew says nothing about now.
#[gpui::test]
fn a_limit_that_began_anew_is_no_warning(cx: &mut TestAppContext) {
    for (used, renews_in, wanted) in [(79, 5, "rings Codex 79"), (80, 5, "rings Codex 80 warns"), (100, -5, "rings Codex 12")] {
        let mut cx = cx.clone();
        let tools = vec![tool("Codex", vec![limit(300, used, renews_in), limit(10_080, 12, 900)])];
        let (_, _, cx) = with(Settings::default(), tools, &mut cx);
        assert!(sees(cx, wanted), "{wanted}");
    }
}

/// AC-3.
#[gpui::test]
fn nothing_is_asked_behind_another_window_or_with_the_switch_off(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(Settings::default(), vec![codex()], cx);
    assert_eq!(asked(&fake), 1, "as soon as it runs");
    later(&mut fake, &shell, 14, cx);
    assert_eq!(asked(&fake), 1);
    cx.deactivate_window();
    later(&mut fake, &shell, 2, cx);
    assert_eq!(asked(&fake), 1, "behind another window");
    cx.update(|window, _| window.activate_window());
    fake.show(cx);
    assert_eq!(asked(&fake), 2);
    // Another agent begins: it is not waited for.
    runs(&mut fake, &["Codex", "Antigravity"]);
    fake.show(cx);
    assert_eq!(asked(&fake), 3);
    for off in [|s: &mut Settings| s.usage_asks = false, |s: &mut Settings| (s.usage_asks, s.usage_bars) = (true, false)] {
        shell.update_in(cx, |s, window, cx| s.set(window, cx, off));
        later(&mut fake, &shell, 60, cx);
        assert_eq!(asked(&fake), 3);
    }
    assert!(!sees(cx, "rings Codex 86 warns"), "put away");
}

#[gpui::test]
fn nothing_is_asked_without_an_agent_or_of_a_service_from_before(cx: &mut TestAppContext) {
    let (fake, _, cx) = at_work_with(Settings::default(), cx, |fake| fake.look.agents = Some(Vec::new()));
    assert_eq!(asked(&fake), 0);
    cx.run_until_parked();
    let mut cx = cx.cx.clone();
    let (mut fake, shell, cx) = at_work_with(Settings::default(), &mut cx, |fake| {
        fake.look.contract = 26;
        runs(fake, &["Codex"]);
    });
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Usage, window, cx));
    fake.run(cx);
    assert_eq!(fake.count(|r| matches!(r, Request::Usage { .. })), 0);
    assert!(sees(cx, "words The local service is from before this page. It comes with the next version of it."));
}

/// U-4, U-5, AC-4.
#[gpui::test]
fn the_page_asks_and_says_how_old_a_value_is(cx: &mut TestAppContext) {
    let old = ToolUsage { read_at_ms: Some(now_ms() - 25 * MINUTE), trouble: Some("timed_out".into()), ..codex() };
    let silent = ToolUsage { says: false, ..tool("GitHub Copilot", vec![]) };
    let out = ToolUsage { trouble: Some("refused".into()), ..tool("Antigravity", vec![]) };
    let settings = Settings { usage_asks: false, ..Settings::default() };
    let (mut fake, shell, cx) = with(settings, vec![out, old, silent], cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Usage, window, cx));
    fake.run(cx);
    let installed = |fake: &Fake| fake.count(|r| matches!(r, Request::Usage { look: UsageLook::Installed }));
    assert_eq!((installed(&fake), asked(&fake)), (1, 0), "the switch is about the other one");
    for words in [
        "words 25 min ago",
        "words It did not answer in time.",
        "words This tool does not tell Weavr its limits.",
        "words It gave no answer. Are you logged in there?",
        "words full again in 35 min",
        "words full again in 3 d 1 h",
        "words 86%",
        "words 5 hours",
        "words Weekly",
    ] {
        assert!(sees(cx, words), "{words}");
    }
    read_it(cx);
    let again = cx.debug_bounds("button Refresh").unwrap().center();
    cx.simulate_click(again, Modifiers::default());
    fake.run(cx);
    assert_eq!(installed(&fake), 2);
}

/// The two switches, and that the second is not there without the first.
#[gpui::test]
fn the_switches_are_kept(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(Settings::default(), vec![codex()], cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Usage, window, cx));
    fake.run(cx);
    read_it(cx);
    let press = |what: &'static str, fake: &mut Fake, cx: &mut VisualTestContext| {
        let at = cx.debug_bounds(what).unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        fake.run(cx);
        read_it(cx);
    };
    press("switch Ask by itself", &mut fake, cx);
    assert!(!fake.kept().usage_asks && fake.kept().usage_bars);
    press("switch Show in the bar at the left", &mut fake, cx);
    assert!(!fake.kept().usage_bars);
    assert!(!sees(cx, "switch Ask by itself"));
}

#[gpui::test]
fn numbers_are_written_as_the_language_does(cx: &mut TestAppContext) {
    let settings = Settings { language: Some(Lang::Tr), ..Settings::default() };
    let odd = UsageLimit { window_mins: None, about: Some("Ay sınırı".into()), used_percent: 40, renews_at_ms: None };
    let (mut fake, shell, cx) = with(settings, vec![tool("Codex", vec![limit(300, 86, 130), odd])], cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Usage, window, cx));
    fake.run(cx);
    for words in ["words %86", "words 5 saatlik", "words 2 sa 10 dk sonra yenilenir", "words Ay sınırı"] {
        assert!(sees(cx, words), "{words}");
    }
}

/// The name of a limit is one line, however little room its card has.
#[gpui::test]
fn no_name_is_broken_in_a_narrow_window(cx: &mut TestAppContext) {
    let settings = Settings { language: Some(Lang::Tr), ..Settings::default() };
    let limits = || vec![limit(300, 100, 157), limit(10_080, 32, 9700)];
    let (mut fake, shell, cx) = with(settings, vec![tool("Antigravity", limits()), tool("Codex", limits())], cx);
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Usage, window, cx));
    for width in [640., 700., 760., 820., 900., 1000., 1400.] {
        cx.simulate_resize(size(px(width), px(560.)));
        fake.run(cx);
        for words in ["words 5 saatlik", "words Haftalık", "words %100"] {
            let b = cx.debug_bounds(words).unwrap();
            assert!(b.size.height < px(24.), "{words} at {width}: {b:?}");
        }
    }
}

/// U-3: what Claude Code told by itself is seen a minute later at most, also with the switch off:
/// that starts no program.
#[gpui::test]
fn what_a_tool_told_by_itself_comes_every_minute(cx: &mut TestAppContext) {
    let settings = Settings { usage_asks: false, ..Settings::default() };
    let not_yet = ToolUsage { trouble: Some("not_yet".into()), ..tool("Claude Code", vec![]) };
    let (mut fake, shell, cx) = with(settings, vec![not_yet], cx);
    let known = |fake: &Fake| fake.count(|r| matches!(r, Request::Usage { look: UsageLook::Known }));
    let before = known(&fake);
    assert!(!sees(cx, "rings Claude Code 91 warns"));
    fake.usage = vec![tool("Claude Code", vec![limit(300, 20, 100), limit(10_080, 91, 3000)])];
    fake.show(cx);
    assert_eq!(known(&fake), before, "not with every look");
    shell.update(cx, |s, _| s.usage.known_ms -= MINUTE);
    fake.show(cx);
    assert_eq!((known(&fake), asked(&fake)), (before + 1, 0));
    assert!(sees(cx, "rings Claude Code 91 warns"));
    cx.deactivate_window();
    shell.update(cx, |s, _| s.usage.known_ms -= MINUTE);
    fake.show(cx);
    assert_eq!(known(&fake), before + 1, "behind another window");
}

/// `adapter-19` AC-4.
#[gpui::test]
fn the_versions_stand_below_and_an_update_runs_in_a_terminal(cx: &mut TestAppContext) {
    let (mut fake, shell, cx) = with(Settings::default(), vec![codex()], cx);
    let version = |tool: &str, name: &str, version: Option<&str>, update: &[&str]| weavr_client::ToolVersion {
        tool: tool.into(),
        name: name.into(),
        version: version.map(str::to_owned),
        update: update.iter().map(|w| (*w).to_owned()).collect(),
    };
    fake.versions = vec![
        version("codex", "Codex", Some("0.180.0"), &["C:\\bin\\codex.exe", "update"]),
        version("copilot", "GitHub Copilot", None, &[]),
    ];
    // A later service has them on the page of the agents.
    fake.look.contract = 36;
    fake.show(cx);
    cx.simulate_resize(size(px(1400.), px(1100.)));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Usage, window, cx));
    fake.run(cx);
    assert!(sees(cx, "version Codex") && sees(cx, "cut 0.180.0") && sees(cx, "cut did not say its version"));
    assert!(!sees(cx, "button Update GitHub Copilot"));
    read_it(cx);
    assert!(click_seen(cx, "Update"));
    fake.run(cx);
    let started = fake.asked.iter().filter_map(|r| match r {
        Request::StartSession { program, args, alias, .. } => Some((program.clone(), args.clone(), alias.clone())),
        _ => None,
    });
    let started: Vec<_> = started.collect();
    assert_eq!(started, [(Some("C:\\bin\\codex.exe".into()), vec!["update".into()], Some("update-codex".into()))]);
}

fn used(day: i64, model: &str, output: u64) -> DayTokens {
    let tokens = Tokens { input: 1_000, output, cache_read: 400_000_000, cache_written: 0 };
    DayTokens { day, models: vec![ModelTokens { model: model.into(), tokens }] }
}

/// A day in January 2027.
const TODAY: i64 = 20_820;

fn counted() -> TokenCounts {
    let one = |id: &str, tool: &str, name: &str, on: bool, days: Vec<DayTokens>| EntryTokens {
        id: id.into(),
        tool: tool.into(),
        name: name.into(),
        tells: id != "silent",
        on,
        days,
    };
    let days = (0..7).map(|ago| used(TODAY - ago, "opus-5", 1_200_000 - 150_000 * ago as u64)).collect();
    let entries = vec![
        one("claude-code", "claude-code", "Claude Code", true, days),
        one("own-1", "claude-code", "Işık demo", true, vec![used(TODAY, "sonnet", 20_000)]),
        one("codex", "codex", "Codex", false, Vec::new()),
        one("silent", "silent", "Sessiz", false, Vec::new()),
    ];
    let worked = Some(Worked { since_ms: TODAY * 86_400_000, started: 14, ms: 12_000_000 });
    TokenCounts { today: TODAY, entries, reading: None, worked }
}

fn counting(settings: Settings, cx: &mut TestAppContext) -> (Fake, Entity<Shell>, &mut VisualTestContext) {
    let (mut fake, shell, cx) = with(settings, vec![codex()], cx);
    fake.tokens = counted();
    cx.simulate_resize(size(px(1500.), px(1800.)));
    shell.update_in(cx, |s, window, cx| s.open_settings_page(Page::Usage, window, cx));
    fake.run(cx);
    read_it(cx);
    (fake, shell, cx)
}

fn press(what: &str, fake: &mut Fake, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(what.to_owned().leak()).unwrap_or_else(|| panic!("no {what}")).center();
    cx.simulate_click(at, Modifiers::default());
    fake.run(cx);
    read_it(cx);
}

fn counts(fake: &Fake) -> Vec<(String, bool)> {
    let all = fake.asked.iter().filter_map(|r| match r {
        Request::CountTokens { entry, on } => Some((entry.clone(), *on)),
        _ => None,
    });
    all.collect()
}

/// `adapter-21`, T-1, T-2, T-4, T-6, T-8, T-9.
#[gpui::test]
fn what_was_used_stands_by_day_and_agent_and_is_counted_only_when_wanted(cx: &mut TestAppContext) {
    let (mut fake, _, cx) = counting(Settings::default(), cx);
    for words in [
        "words 5.3 M written and answered, and 3.2 B from the cache",
        "words opus-5",
        "words The records of this tool have no numbers.",
        "words Since 2 January: agents started in Weavr: 14. Together they worked 3 h 20 min.",
        "tokens day 6 1222000",
    ] {
        assert!(sees(cx, words), "{words}");
    }
    assert!(sees(cx, "tokens of own-1") && !sees(cx, "count silent"));
    let (first, last) = (cx.debug_bounds("tokens day 0 301000").unwrap(), cx.debug_bounds("tokens day 6 1222000").unwrap());
    assert!(first.right() < last.left());

    press("count codex", &mut fake, cx);
    assert_eq!(counts(&fake), [("codex".to_owned(), true)]);
    press("switch Count tokens of Claude Code", &mut fake, cx);
    assert_eq!(counts(&fake).len(), 1, "it is asked about first");
    press("button Cancel", &mut fake, cx);
    press("switch Count tokens of Claude Code", &mut fake, cx);
    press("button Stop and delete", &mut fake, cx);
    assert_eq!(counts(&fake)[1], ("claude-code".to_owned(), false));

    press("choice 30 days", &mut fake, cx);
    assert!(fake.asked.iter().any(|r| matches!(r, Request::TokenCounts { days: 30 })));
    assert!(sees(cx, "tokens day 29 21000"));
}

/// AC-6, T-7: nothing is on, it reads, and a service from before.
#[gpui::test]
fn the_part_while_it_reads_and_before_it_was_turned_on(cx: &mut TestAppContext) {
    let settings = Settings { language: Some(Lang::Tr), ..Settings::default() };
    let (mut fake, shell, cx) = counting(settings, cx);
    assert!(sees(cx, "words 5,3 M girdi ve çıktı, ayrıca 3,2 Mr önbellek"));
    fake.tokens.reading = Some(Reading { done: 12, of: 843 });
    shell.update_in(cx, |s, window, cx| s.load_tokens(window, cx));
    fake.run(cx);
    assert!(sees(cx, "words Kayıtlar okunuyor: 12 / 843. Şimdiye kadar sayılanlar burada."));
    fake.tokens.entries.iter_mut().for_each(|one| (one.on, one.days) = (false, Vec::new()));
    (fake.tokens.reading, fake.tokens.worked) = (None, None);
    shell.update_in(cx, |s, window, cx| s.load_tokens(window, cx));
    fake.run(cx);
    assert!(!sees(cx, "tokens chart") && sees(cx, "count claude-code"));

    fake.look.contract = 37;
    let before = fake.count(|r| matches!(r, Request::TokenCounts { .. }));
    fake.show(cx);
    shell.update_in(cx, |s, window, cx| s.load_tokens(window, cx));
    fake.run(cx);
    assert!(!sees(cx, "count claude-code"));
    assert_eq!(fake.count(|r| matches!(r, Request::TokenCounts { .. })), before);
}
