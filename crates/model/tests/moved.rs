//! What a move that is taken back gives back, and what it leaves as it is now.
#![allow(clippy::unwrap_used)]
use weavr_app_model::moved::Moved;
use weavr_app_model::panes::stand_alike;
use weavr_types::{Direction, Layout, PaneId, Panes, SessionId, SplitDir};

fn session(n: u8) -> SessionId {
    SessionId::parse(&format!("ses_{n:032x}")).unwrap()
}

/// a and b side by side in the first tab, c in the second.
fn three() -> (Layout, [PaneId; 3]) {
    let mut layout = Layout::new(Some(session(1)));
    let a = layout.tabs[0].focus;
    let b = layout.split(a, SplitDir::SideBySide).unwrap();
    layout.assign(b, session(2));
    let c = layout.new_tab("2");
    layout.assign(c, session(3));
    layout.active_tab = 0;
    (layout, [a, b, c])
}

fn titles(layout: &Layout) -> Vec<Option<&str>> {
    layout.tabs.iter().map(|tab| tab.title.as_deref()).collect()
}

#[test]
fn everything_is_as_before() {
    let (before, [a, b, c]) = three();
    type Move = fn(&mut Layout, [PaneId; 3]) -> (Panes, bool);
    let moves: [Move; 4] = [
        |l, [a, _, _]| (Panes::One(a), l.move_to_row(Panes::One(a), 1)),
        |l, [a, _, c]| (Panes::One(a), l.move_beside(Panes::One(a), Direction::Up, Panes::One(c))),
        |l, [a, _, c]| (Panes::Tab(c), l.move_beside(Panes::Tab(c), Direction::Left, Panes::Tab(a))),
        |l, [_, _, c]| (Panes::Tab(c), l.move_to_row(Panes::Tab(c), 0)),
    ];
    for one in moves {
        let mut after = before.clone();
        let (what, moved) = one(&mut after, [a, b, c]);
        assert!(moved && !stand_alike(&before, &after));
        let moved = Moved::new(what, before.clone(), after.clone());
        assert!(moved.stands(&after) && !moved.stands(&before));
        assert_eq!(moved.taken_back(&after), before);
    }
}

/// `arrange-3` AC-7: the place and the pin come back, also where only the pin was changed.
#[test]
fn ac_7_the_pin_is_as_before() {
    let (plain, [a, b, c]) = three();
    let mut pinned = plain.clone();
    assert!(pinned.pin_tab(c, true));
    type Move = fn(&mut Layout, [PaneId; 3]) -> (Panes, bool);
    let moves: [(&Layout, Move); 6] = [
        (&plain, |l, [_, _, c]| (Panes::Tab(c), l.pin_tab(c, true))),
        // It stands first already.
        (&plain, |l, [a, _, _]| (Panes::Tab(a), l.pin_tab(a, true))),
        (&pinned, |l, [_, _, c]| (Panes::Tab(c), l.pin_tab(c, false))),
        (&pinned, |l, [_, _, c]| (Panes::Tab(c), l.move_to_row(Panes::Tab(c), 2))),
        (&pinned, |l, [a, _, _]| (Panes::One(a), l.move_to_row(Panes::One(a), 0))),
        (&pinned, |l, [a, _, c]| (Panes::Tab(c), l.move_beside(Panes::Tab(c), Direction::Up, Panes::One(a)))),
    ];
    for (at, (before, one)) in moves.into_iter().enumerate() {
        let mut after = before.clone();
        let (what, changed) = one(&mut after, [a, b, c]);
        assert!(changed, "{at}");
        let moved = Moved::new(what, before.clone(), after.clone());
        assert!(moved.stands(&after) && !moved.stands(before), "{at}");
        assert_eq!(moved.taken_back(&after), *before, "{at}");
    }
    // Pinned since, where it stood: taking back the move before would undo that too.
    let mut after = plain.clone();
    assert!(after.move_to_row(Panes::One(a), 0));
    let moved = Moved::new(Panes::One(a), plain, after.clone());
    assert!(after.pin_tab(a, true) && !moved.stands(&after));
}

/// Which pane is chosen, what runs in it and what a tab is called is no other place. A size is.
#[test]
fn only_places_and_sizes_count() {
    let (before, [a, b, _]) = three();
    let mut after = before.clone();
    assert!(after.move_beside(Panes::One(a), Direction::Right, Panes::One(b)));
    let moved = Moved::new(Panes::One(a), before, after.clone());
    let mut now = after.clone();
    now.active_tab = 1;
    now.tabs[0].focus = b;
    now.tabs[0].title = Some("checks".into());
    now.assign(b, session(9));
    assert!(moved.stands(&now));
    now.resize(a, 40);
    assert!(!moved.stands(&now));
}

#[test]
fn a_new_name_goes_to_the_tab_that_got_it() {
    let (mut before, [a, _, c]) = three();
    before.tabs[1].title = Some("notes".into());
    // c goes into the first tab: the name given to that is not one for c.
    let mut after = before.clone();
    assert!(after.move_beside(Panes::Tab(c), Direction::Left, Panes::Tab(a)));
    let mut now = after.clone();
    now.tabs[0].title = Some("shop".into());
    let moved = Moved::new(Panes::Tab(c), before.clone(), after);
    assert_eq!(titles(&moved.taken_back(&now)), [Some("shop"), Some("notes")]);
    // a gets a tab of its own: its name goes with that tab.
    let mut after = before.clone();
    assert!(after.move_to_row(Panes::One(a), 1));
    let mut now = after.clone();
    now.tabs[1].title = Some("alone".into());
    now.tabs[2].title = None;
    let moved = Moved::new(Panes::One(a), before.clone(), after);
    assert_eq!(titles(&moved.taken_back(&now)), [None, None]);
    // A whole tab in the row keeps the name it gets there.
    let mut after = before.clone();
    assert!(after.move_to_row(Panes::Tab(c), 0));
    let mut now = after.clone();
    now.tabs[0].title = Some("drafts".into());
    let moved = Moved::new(Panes::Tab(c), before, after);
    assert_eq!(titles(&moved.taken_back(&now)), [None, Some("drafts")]);
}

/// A terminal that was started again, and a pane that was emptied, stay so.
#[test]
fn what_runs_in_the_panes_is_that_of_now() {
    let (before, [a, b, _]) = three();
    let mut after = before.clone();
    assert!(after.move_to_row(Panes::One(a), 2));
    let mut now = after.clone();
    now.assign(b, session(9));
    let text = serde_json::to_string(&now).unwrap().replace(&format!("\"{}\"", session(1).as_str()), "null");
    now = serde_json::from_str(&text).unwrap();
    let back = Moved::new(Panes::One(a), before, after).taken_back(&now);
    assert_eq!((back.tabs[0].root.leaf(a), back.tabs[0].root.leaf(b)), (Some(None), Some(Some(&session(9)))));
}
