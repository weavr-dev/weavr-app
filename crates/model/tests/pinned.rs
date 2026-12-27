//! `arrange-3`: what a small tab shows, and what is offered for it.
#![allow(clippy::unwrap_used)]
use weavr_app_model::keymap::{Command, Side};
use weavr_app_model::pinned::{KEEPS_PINS, State, count, letters, says_place, state, stays, step, turns};
use weavr_app_model::text::{Lang, Texts};
use weavr_app_model::watch::Mark;
use weavr_types::{Layout, PaneId, Panes, SplitDir};

const P: [PaneId; 6] = [PaneId(0), PaneId(1), PaneId(2), PaneId(3), PaneId(4), PaneId(5)];

/// Pane 0 and panes 1 and 2 in two pinned tabs; panes 3, 4 and 5 in three others.
fn two_pinned() -> Layout {
    let mut layout = Layout::new(None);
    layout.new_tab("2");
    layout.split(P[1], SplitDir::SideBySide).unwrap();
    for name in ["3", "4", "5"] {
        layout.new_tab(name);
    }
    assert!(layout.pin_tab(P[0], true) && layout.pin_tab(P[1], true));
    layout
}

#[test]
fn ac_5_the_letters_are_the_first_two_of_the_name() {
    for (name, wanted) in [
        ("server", "se"),
        ("Server", "Se"),
        // Not the first of two words.
        ("shop-api", "sh"),
        ("web", "we"),
        ("7", "7"),
        ("ışık", "ış"),
        ("İade", "İa"),
        // One sign that is made of two characters.
        ("o\u{308}de", "o\u{308}d"),
        ("計算書", "計算"),
        // Only what is a letter, unless there is none.
        ("  - api", "ap"),
        ("a-b", "ab"),
        ("🚀 api", "ap"),
        ("🚀", "🚀"),
        ("- -", "--"),
        ("", ""),
    ] {
        assert_eq!(letters(name), wanted, "{name}");
    }
}

#[test]
fn ac_5_the_place_is_said_where_two_have_one_name() {
    let names = ["server", "api", "server", "Api"].map(str::to_owned);
    assert_eq!([0, 1, 2, 3, 4].map(|tab| says_place(&names, tab)), [true, false, true, false, false]);
}

#[test]
fn ac_4_the_corner_says_what_presses_most() {
    let works = |mark| Some(State::Works(mark));
    let (ok, wrong, left) = ((Some(0), false), (Some(3), false), (Some(1), true));
    type Of<'a> = (&'a [Option<Mark>], &'a [(Option<i32>, bool)], Option<State>);
    let cases: &[Of] = &[
        (&[], &[], None),
        (&[None], &[], None),
        (&[Some(Mark::Working)], &[], works(Mark::Working)),
        (&[Some(Mark::Background), Some(Mark::Tool), None], &[], works(Mark::Tool)),
        (&[Some(Mark::Thinking), Some(Mark::Done)], &[], Some(State::Done)),
        (&[Some(Mark::Done), Some(Mark::Waiting)], &[wrong], Some(State::Waits)),
        (&[Some(Mark::Done)], &[wrong], Some(State::Failed(3))),
        (&[], &[ok, wrong], Some(State::Failed(3))),
        (&[], &[ok], Some(State::Finished)),
        (&[], &[(None, false)], Some(State::Ended)),
        // It was stopped, so its code is no fault.
        (&[], &[left], Some(State::Left)),
        // What ended well is no news beside one that runs.
        (&[None], &[ok, (None, false), left], None),
        (&[None], &[wrong], Some(State::Failed(3))),
    ];
    for (runs, ended, wanted) in cases {
        assert_eq!(state(runs, ended), *wanted, "{runs:?} {ended:?}");
    }
}

/// Each has other words, in both languages.
#[test]
fn ac_4_every_state_is_said_differently() {
    let marks = [Mark::Background, Mark::Working, Mark::Tool, Mark::Thinking].map(State::Works);
    let all = [State::Left, State::Ended, State::Finished, State::Done, State::Failed(1), State::Waits];
    for lang in [Lang::En, Lang::Tr] {
        let texts = Texts::new(lang);
        let words = all.iter().chain(&marks).map(|state| texts.get(state.text()));
        let words: std::collections::BTreeSet<_> = words.collect();
        assert_eq!(words.len(), all.len() + marks.len(), "{words:?}");
    }
}

#[test]
fn ac_1_a_whole_tab_can_be_pinned_and_unpinned() {
    let layout = two_pinned();
    let offered = |of| turns(&layout, of, KEEPS_PINS);
    assert_eq!([Panes::Tab(P[0]), Panes::Tab(P[2]), Panes::Tab(P[3])].map(offered), [Some(false), Some(false), Some(true)]);
    // In the menu of a pane only if it is alone in its tab.
    assert_eq!([0, 1, 2, 3].map(|n| offered(Panes::One(P[n]))), [Some(false), None, None, Some(true)]);
    assert_eq!(offered(Panes::Tab(PaneId(9))), None);
    // What is offered is what the layout does.
    for pane in [P[0], P[1], P[3], P[5]] {
        let mut after = layout.clone();
        assert!(after.pin_tab(pane, offered(Panes::Tab(pane)).unwrap()), "{pane:?}");
    }
}

#[test]
fn ac_6_an_older_service_is_offered_no_pin() {
    let layout = two_pinned();
    for pane in P {
        assert_eq!(turns(&layout, Panes::Tab(pane), KEEPS_PINS - 1), None);
    }
}

#[test]
fn ac_3_no_command_to_close_takes_a_pinned_tab() {
    let layout = two_pinned();
    let kept = |command, of: fn(PaneId) -> Panes| P.map(|pane| stays(&layout, command, of(pane)));
    for command in [Command::CloseTab, Command::ToBackground] {
        assert_eq!(kept(command, Panes::Tab), [true, true, true, false, false, false], "{command:?}");
    }
    // One pane of several goes.
    for command in [Command::ClosePane, Command::ToBackground] {
        assert_eq!(kept(command, Panes::One), [true, false, false, false, false, false], "{command:?}");
    }
    // Its program can be ended, and its name changed.
    for command in [Command::EndProgram, Command::RenameTab] {
        assert_eq!(kept(command, Panes::Tab), [false; 6], "{command:?}");
    }
}

#[test]
fn one_step_stays_in_its_part() {
    let layout = two_pinned();
    assert_eq!(count(&layout), 2);
    let steps = |side| [0, 1, 2, 3, 4].map(|tab| step(&layout, tab, side));
    assert_eq!(steps(Side::Left), [None, Some(0), None, Some(2), Some(3)]);
    assert_eq!(steps(Side::Right), [Some(1), None, Some(3), Some(4), None]);
    assert_eq!((steps(Side::Up), steps(Side::Down)), (steps(Side::Left), steps(Side::Right)));
    // It is offered just where the layout has another place for it.
    for tab in 0..5 {
        for (side, to) in [(Side::Left, tab.max(1) - 1), (Side::Right, tab + 1)] {
            let mut after = layout.clone();
            after.move_tab(tab, to);
            assert_eq!(step(&layout, tab, side).is_some(), after != layout, "{tab} {side:?}");
        }
    }
    // Without a pin all of them are one part.
    let mut plain = layout;
    plain.tabs.iter_mut().for_each(|tab| tab.pinned = false);
    assert_eq!([0, 1, 4].map(|tab| step(&plain, tab, Side::Right)), [Some(1), Some(2), None]);
}
