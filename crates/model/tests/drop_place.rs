//! `arrange-2`: where something lands that is taken to another place.
#![allow(clippy::unwrap_used, clippy::panic)]
use weavr_app_model::drop_place::{Held, LEAST_PANE, Landing, Pin, Place, Refusal, Row, Step};
use weavr_app_model::keymap::Side;
use weavr_app_model::panes::places;
use weavr_types::{Layout, PaneId, Panes, Rect, SplitDir};

const LARGEST_TEXT: f32 = 2.25;
const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Up, Side::Down];

fn area(width: u16, height: u16) -> Rect {
    Rect { x: 0, y: 0, width, height }
}

/// A tab with pane 0, and one with pane 1.
fn two_tabs() -> Layout {
    let mut layout = Layout::new(None);
    layout.new_tab("2");
    layout.active_tab = 0;
    layout
}

fn held(what: Panes, layout: &Layout) -> Held<'_> {
    Held { what, layout, seen: layout.active_tab, alone: None, area: area(1000, 600), scale: 1. }
}

/// The two halves of a pane of 301 pixels are 149 and 151 wide, with a line between them.
#[test]
fn ac_5_a_pane_below_the_least_size_is_refused() {
    let layout = two_tabs();
    let lands = |side, area, scale| {
        let held = Held { area, scale, ..held(Panes::One(PaneId(1)), &layout) };
        match held.landing(Place::Beside(side, Panes::One(PaneId(0)))) {
            Ok(landing) => Ok(landing.room.unwrap()),
            Err(Refusal::NoRoom(room)) => Err(room),
            other => panic!("{other:?}"),
        }
    };
    let right = |x, width| Rect { x, width, ..area(0, 600) };
    let below = |y, height| Rect { y, height, ..area(600, 0) };
    for (width, room, enough) in [(300, right(150, 150), false), (301, right(150, 151), false), (302, right(151, 151), true)] {
        assert_eq!(lands(Side::Right, area(width, 600), 1.), if enough { Ok(room) } else { Err(room) }, "{width} wide");
    }
    for (height, room, enough) in [(168, below(84, 84), false), (169, below(84, 85), false), (170, below(85, 85), true)] {
        assert_eq!(lands(Side::Down, area(600, height), 1.), if enough { Ok(room) } else { Err(room) }, "{height} high");
    }
    // 337.5 by 189 with the largest text.
    for (width, enough) in [(676, false), (677, false), (678, true)] {
        assert_eq!(lands(Side::Right, area(width, 600), LARGEST_TEXT).is_ok(), enough, "{width} wide");
    }
    for (height, enough) in [(378, false), (379, false), (380, true)] {
        assert_eq!(lands(Side::Down, area(800, height), LARGEST_TEXT).is_ok(), enough, "{height} high");
    }
}

const P: [PaneId; 6] = [PaneId(0), PaneId(1), PaneId(2), PaneId(3), PaneId(4), PaneId(5)];

fn beside(side: Side, pane: usize) -> Option<Place> {
    Some(Place::Beside(side, Panes::One(P[pane])))
}

/// Pane 0 at the left; at the right pane 1 above pane 2; and a second tab with pane 3.
fn three_panes_and_a_tab() -> Layout {
    let mut layout = Layout::new(None);
    layout.split(P[0], SplitDir::SideBySide).unwrap();
    layout.split(P[1], SplitDir::Stacked).unwrap();
    layout.new_tab("2");
    layout.active_tab = 0;
    layout
}

/// 40 pixels above the panes, with tabs of 100 pixels from 50 on.
const ROW: Row = Row { left: 50., top: -40., right: 900., bottom: 0., tabs: &[(50., 150.), (150., 250.)] };

/// The panes are 0 to 499, and from 500 on 0 to 299 and 300 to 600, in a room of 1000 by 600.
#[test]
fn ac_1_the_point_says_where_it_lands() {
    let layout = three_panes_and_a_tab();
    let held = held(Panes::One(P[3]), &layout);
    let all = |side| Some(Place::Beside(side, Panes::Tab(P[2])));
    let cases = [
        // Up to 16 pixels from the edge of all panes, from each side.
        ((15.9, 300.), all(Side::Left)),
        ((16., 300.), beside(Side::Left, 0)),
        ((16.1, 300.), beside(Side::Left, 0)),
        ((984.1, 200.), all(Side::Right)),
        ((984., 200.), beside(Side::Right, 1)),
        ((983.9, 200.), beside(Side::Right, 1)),
        ((300., 15.9), all(Side::Up)),
        ((300., 16.), beside(Side::Up, 0)),
        ((300., 584.1), all(Side::Down)),
        ((300., 584.), beside(Side::Down, 0)),
        // In a corner the nearer of the two.
        ((3., 2.), all(Side::Up)),
        ((2., 3.), all(Side::Left)),
        // Each half of a pane, a little before and after the middle between two sides.
        ((750., 140.), beside(Side::Up, 1)),
        ((750., 160.), beside(Side::Down, 1)),
        ((560., 150.), beside(Side::Left, 1)),
        ((940., 150.), beside(Side::Right, 1)),
        // The pane is 499 by 600: on its diagonal both sides are as near, and left comes first.
        ((124.75, 150.), beside(Side::Left, 0)),
        ((124.85, 150.), beside(Side::Up, 0)),
        ((124.75, 149.9), beside(Side::Up, 0)),
        // In a wide pane "left" is more than what is nearer to it than to its upper edge.
        ((600., 320. + 100.), beside(Side::Left, 2)),
        // Before, on and after the lines between two panes.
        ((498.9, 100.), beside(Side::Right, 0)),
        ((499.4, 100.), beside(Side::Right, 0)),
        ((499.6, 100.), beside(Side::Left, 1)),
        ((700., 299.6), beside(Side::Up, 2)),
        // The edges of the room, and outside.
        ((0., 0.), all(Side::Left)),
        ((999.9, 599.9), all(Side::Right)),
        ((1000., 300.), None),
        ((300., 600.), None),
        ((-0.1, 300.), None),
        // The row of tabs: the nearest gap.
        ((50., -40.), Some(Place::Row(0))),
        ((100., -1.), Some(Place::Row(0))),
        ((100.1, -1.), Some(Place::Row(1))),
        ((200., -1.), Some(Place::Row(1))),
        ((200.1, -1.), Some(Place::Row(2))),
        ((899., -1.), Some(Place::Row(2))),
        ((900., -1.), None),
        ((49.9, -1.), None),
        ((100., -40.1), None),
    ];
    for (at, expected) in cases {
        assert_eq!(held.under(at, &ROW), expected, "{at:?}");
    }
    // Where the room begins does not matter.
    let moved = Held { area: Rect { x: 300, y: 80, ..area(1000, 600) }, ..held };
    assert_eq!(moved.under((315.9, 380.), &ROW), all(Side::Left));
    assert_eq!(moved.under((316., 380.), &ROW), beside(Side::Left, 0));
    assert_eq!(moved.under((299.9, 380.), &ROW), None);
}

/// The edge is for all panes only if there are several.
#[test]
fn a_pane_without_neighbours_is_taken_up_to_the_edge() {
    let layout = two_tabs();
    assert_eq!(held(Panes::One(P[1]), &layout).under((1., 300.), &ROW), beside(Side::Left, 0));
}

/// 3.3: another tab is only looked at. What lands there is in front, and a tab that only changes
/// its place in the row leaves the one in front that was there.
#[test]
fn the_tab_that_is_looked_at_is_not_yet_in_front() {
    let layout = three_panes_and_a_tab();
    let held = Held { seen: 1, ..held(Panes::One(P[0]), &layout) };
    let place = held.under((900., 300.), &ROW).unwrap();
    assert_eq!(Some(place), beside(Side::Right, 3));
    let landing = held.landing(place).unwrap();
    assert_eq!((landing.tab, landing.layout.active_tab), (1, 1));
    assert_eq!(landing.room, Some(Rect { x: 500, width: 500, ..area(0, 600) }));

    let row = Held { what: Panes::Tab(P[0]), ..held }.landing(Place::Row(2)).unwrap();
    assert_eq!((row.tab, row.layout.active_tab, row.room), (1, 1, None));
    assert_eq!(layout.active_tab, 0);
}

#[test]
fn why_nothing_lands_is_told_apart() {
    let layout = three_panes_and_a_tab();
    let why = |held: Held, place| held.landing(place).unwrap_err();
    let one = held(Panes::One(P[0]), &layout);
    let at = |side, pane| Place::Beside(side, pane);
    // As it is.
    assert_eq!(why(one, at(Side::Left, Panes::Tab(P[1]))), Refusal::Here);
    assert_eq!(why(one, at(Side::Up, Panes::One(P[0]))), Refusal::Here);
    let tab = Held { what: Panes::Tab(P[0]), ..one };
    assert_eq!(why(tab, at(Side::Up, Panes::One(P[1]))), Refusal::Here);
    assert_eq!([why(tab, Place::Row(0)), why(tab, Place::Row(1))], [Refusal::Here; 2]);
    // The pane beside it, what is held, or the gap is gone by now.
    let gone = Panes::One(PaneId(9));
    assert_eq!(why(one, at(Side::Up, gone)), Refusal::Nothing);
    assert_eq!(why(one, Place::Row(3)), Refusal::Nothing);
    let away = Held { what: gone, ..one };
    assert_eq!(why(away, Place::Row(0)), Refusal::Nothing);
    assert_eq!((away.arrow(None, Side::Up), away.page(true), away.toward(Side::Up), away.own_tab()), (None, None, None, None));
    // D-7: one pane is shown alone.
    let alone = Held { alone: Some(P[1]), ..one };
    assert_eq!(alone.under((700., 300.), &ROW), None);
    assert_eq!(why(alone, at(Side::Up, Panes::One(P[1]))), Refusal::Nothing);
    assert!(alone.landing(Place::Row(1)).is_ok());
    assert_eq!(alone.toward(Side::Right), None);
    for side in SIDES {
        assert_eq!(alone.arrow(None, side), Some(Step { seen: 0, place: Place::Row(1) }));
    }
}

/// Only what the move itself makes too small is a reason.
#[test]
fn a_pane_that_was_small_before_does_not_stop_the_others() {
    let mut layout = three_panes_and_a_tab();
    layout.resize(P[1], -400);
    let one = Held { area: area(1000, 800), ..held(Panes::One(P[3]), &layout) };
    assert_eq!(places(&layout.tabs[0], one.area)[1].1.height, 79);
    assert!(one.landing(Place::Beside(Side::Left, Panes::One(P[0]))).is_ok());
    // It would lose half of its width.
    assert!(matches!(one.landing(Place::Beside(Side::Left, Panes::Tab(P[0]))), Err(Refusal::NoRoom(_))));
}

/// 3.5: to that side of a pane, to the pane beyond, to that side of all, and above that to the row.
#[test]
fn ac_8_an_arrow_goes_from_place_to_place() {
    let layout = three_panes_and_a_tab();
    let mut held = held(Panes::One(P[3]), &layout);
    held.seen = 1;
    let start = held.page(false);
    assert_eq!(start, Some(Step { seen: 0, place: beside(Side::Right, 2).unwrap() }));
    let mut at = start.unwrap();
    let mut press = |side| {
        held.seen = at.seen;
        let next = held.arrow(Some(at.place), side);
        at = next.unwrap_or(at);
        next.map(|step| step.place)
    };
    let all = |side, from: usize| Some(Place::Beside(side, Panes::Tab(P[from])));
    assert_eq!(press(Side::Right), all(Side::Right, 2));
    assert_eq!(press(Side::Right), None);
    // Back to the pane that it came from.
    assert_eq!(press(Side::Left), beside(Side::Left, 2));
    assert_eq!(press(Side::Left), beside(Side::Left, 0));
    assert_eq!(press(Side::Up), beside(Side::Up, 0));
    assert_eq!(press(Side::Up), all(Side::Up, 0));
    // Tab 2 stands behind the first one already, so only the gap before it is one.
    assert_eq!(press(Side::Up), Some(Place::Row(0)));
    assert_eq!([press(Side::Left), press(Side::Right), press(Side::Up)], [None; 3]);
    assert_eq!(press(Side::Down), beside(Side::Right, 2));
}

/// The rows of the menu: beside the next pane there, or beside all panes where there is none.
#[test]
fn ac_9_a_menu_names_the_place() {
    let layout = three_panes_and_a_tab();
    let pane = |n: usize| held(Panes::One(P[n]), &layout);
    assert_eq!(pane(1).toward(Side::Left), beside(Side::Left, 0));
    assert_eq!(pane(1).toward(Side::Down), beside(Side::Down, 2));
    assert_eq!(pane(1).toward(Side::Right), Some(Place::Beside(Side::Right, Panes::Tab(P[2]))));
    assert_eq!(pane(0).landing(pane(0).toward(Side::Left).unwrap()), Err(Refusal::Here));
    assert_eq!(pane(1).own_tab(), Some(Place::Row(1)));
    assert_eq!(pane(1).landing(Place::Row(1)).unwrap().tab, 1);
    // Alone in its tab it has one, and nothing to go beside.
    assert_eq!(pane(3).landing(pane(3).own_tab().unwrap()), Err(Refusal::Here));
    assert_eq!(pane(3).toward(Side::Left), None);
}

/// Pane 0 and panes 1 and 2 in two pinned tabs, panes 3 and 4 and then 5 in two that are not.
fn two_pinned() -> Layout {
    let mut layout = Layout::new(None);
    layout.new_tab("2");
    layout.split(P[1], SplitDir::SideBySide).unwrap();
    layout.new_tab("3");
    layout.split(P[3], SplitDir::SideBySide).unwrap();
    layout.new_tab("4");
    assert!(layout.pin_tab(P[0], true) && layout.pin_tab(P[1], true));
    layout
}

/// `arrange-3` 3.2: what is said of the pin, and what comes of it.
#[test]
fn ac_1_carrying_pins_and_unpins_and_says_so() {
    let layout = two_pinned();
    let (tab, one) = (|n: usize| Panes::Tab(P[n]), |n: usize| Panes::One(P[n]));
    let row = Place::Row;
    let at = |of| Place::Beside(Side::Right, of);
    let (set, gone) = (Ok(Some(Pin::Set)), Ok(Some(Pin::Gone)));
    let cases = [
        // Before a pinned one it is pinned; at the border and behind it, it is not.
        (tab(5), [row(0), row(1), row(2)], [set, set, Ok(None)]),
        (one(5), [row(0), row(1), row(2)], [set, set, Ok(None)]),
        (one(3), [row(1), row(2), row(4)], [set, Ok(None), Ok(None)]),
        // Among the pinned ones and up to the border it keeps its pin.
        (tab(0), [row(1), row(2), row(3)], [Err(Refusal::Here), Ok(None), gone]),
        (one(0), [row(0), row(2), row(4)], [Err(Refusal::Here), Ok(None), gone]),
        (tab(1), [row(0), row(2), row(4)], [Ok(None), Err(Refusal::Here), gone]),
        // One pane of several: the tab that it leaves stays pinned, and it had no pin of its own.
        (one(1), [row(0), row(1), row(2)], [set, set, Ok(None)]),
        // Over the panes of another one, pinned or not, a pinned tab is one no more.
        (tab(0), [at(one(5)), at(tab(3)), at(one(1))], [gone; 3]),
        (one(0), [at(one(5)), at(tab(3)), at(one(1))], [gone; 3]),
        (one(1), [at(one(5)), at(one(0)), at(one(2))], [Ok(None); 3]),
        (tab(5), [at(one(0)), at(tab(1)), at(one(3))], [Ok(None); 3]),
    ];
    for (what, places, wanted) in cases {
        for (place, wanted) in places.into_iter().zip(wanted) {
            let landing = held(what, &layout).landing(place);
            let pin = landing.as_ref().map(|landing| landing.pin).map_err(|why| *why);
            assert_eq!(pin, wanted, "{what:?} {place:?}");
            let Ok(Landing { layout, tab, pin: Some(pin), room }) = landing else { continue };
            let is_pinned = layout.tabs[tab].pinned;
            // Over panes it is in the tab of others, whose pin that is.
            assert!(is_pinned == (pin == Pin::Set) || room.is_some(), "{what:?} {place:?}");
        }
    }
}

/// AC-6: with a service from before pins there are none, and nothing is said of any.
#[test]
fn ac_6_without_pinned_tabs_nothing_is_said_of_pins() {
    let mut layout = two_pinned();
    layout.tabs.iter_mut().for_each(|tab| tab.pinned = false);
    for what in [Panes::Tab(P[5]), Panes::One(P[1]), Panes::One(P[0])] {
        let landings = (0..=4).filter_map(|gap| held(what, &layout).landing(Place::Row(gap)).ok());
        let said: Vec<_> = landings.map(|landing| landing.pin).collect();
        assert!(said.len() > 2 && said.iter().all(Option::is_none), "{what:?}: {said:?}");
    }
}

/// A tab of its own is not one more pinned one, wherever in the row it comes from.
#[test]
fn a_pane_out_of_a_pinned_tab_gets_one_behind_all_of_them() {
    let mut layout = two_pinned();
    // Panes 1 and 2 in the first of the two.
    layout.move_tab(1, 0);
    let place = held(Panes::One(P[1]), &layout).own_tab();
    assert_eq!(place, Some(Place::Row(2)));
    let landing = held(Panes::One(P[1]), &layout).landing(place.unwrap()).unwrap();
    assert_eq!((landing.tab, landing.pin, landing.layout.tabs[2].pinned), (2, None, false));
    // Those that are alone in theirs have one already.
    for n in [0, 5] {
        let one = held(Panes::One(P[n]), &layout);
        assert_eq!(one.landing(one.own_tab().unwrap()), Err(Refusal::Here), "{n}");
    }
}

/// Always the same numbers.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % end as u64) as usize
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }
}

struct Case {
    layout: Layout,
    what: Panes,
    seen: usize,
    alone: Option<PaneId>,
    area: Rect,
    scale: f32,
}

impl Case {
    fn new(seed: u64) -> Case {
        let mut by = Numbers(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
        let mut layout = Layout::new(None);
        for _ in 0..by.below(9) {
            if by.below(3) == 0 {
                layout.new_tab("more");
                continue;
            }
            let all = all_panes(&layout);
            let pane = by.one(&all);
            layout.split(pane, by.one(&[SplitDir::SideBySide, SplitDir::Stacked]));
            layout.resize(pane, by.one(&[-400, -200, 0, 0, 100, 400]));
        }
        layout.active_tab = by.below(layout.tabs.len());
        let all = all_panes(&layout);
        let what = if by.below(3) == 0 { Panes::Tab(by.one(&all)) } else { Panes::One(by.one(&all)) };
        let alone = (by.below(8) == 0).then(|| by.one(&all));
        // In every second one some tabs are pinned.
        for (n, pane) in all.iter().enumerate() {
            if seed.is_multiple_of(2) && (seed / 2 + n as u64).is_multiple_of(3) {
                layout.pin_tab(*pane, true);
            }
        }
        let (width, height) = by.one(&[(1, 1), (400, 260), (1000, 600), (2560, 1400)]);
        let area = Rect { x: by.one(&[0, 268]), y: by.one(&[0, 46]), width, height };
        Case { what, seen: by.below(layout.tabs.len()), alone, area, scale: by.one(&[1., LARGEST_TEXT]), layout }
    }

    fn held(&self, seen: usize) -> Held<'_> {
        Held { what: self.what, layout: &self.layout, seen, alone: self.alone, area: self.area, scale: self.scale }
    }

    /// Whatever could be named in this tab and in the row.
    fn places(&self, seen: usize) -> Vec<Place> {
        let panes = self.layout.tabs[seen].root.leaves();
        let of = panes.iter().flat_map(|(pane, _)| [Panes::One(*pane), Panes::Tab(*pane)]);
        let beside = of.flat_map(|of| SIDES.map(|side| Place::Beside(side, of)));
        beside.chain((0..=self.layout.tabs.len()).map(Place::Row)).collect()
    }

    /// What comes of each place where something would change, also where it is refused for its size.
    fn results(&self, seen: usize) -> Vec<Layout> {
        let mut out = Vec::new();
        for place in self.places(seen) {
            if !matches!(self.held(seen).landing(place), Err(Refusal::Here | Refusal::Nothing)) {
                let result = self.after(place);
                if !out.contains(&result) {
                    out.push(result);
                }
            }
        }
        out
    }

    /// The move as the layout itself does it.
    fn after(&self, place: Place) -> Layout {
        let mut layout = self.layout.clone();
        assert!(match place {
            Place::Beside(side, of) => layout.move_beside(self.what, side.into(), of),
            Place::Row(gap) => layout.move_to_row(self.what, gap),
        });
        layout
    }
}

fn all_panes(layout: &Layout) -> Vec<PaneId> {
    layout.tabs.iter().flat_map(|tab| tab.root.leaves()).map(|(pane, _)| pane).collect()
}

/// AC-1: what is painted is what comes of saving it.
#[test]
fn what_is_painted_is_the_room_in_the_layout_that_is_saved() {
    let (mut landed, mut refused, mut pins) = (0, 0, 0);
    for seed in 1..=200 {
        let case = Case::new(seed);
        let held = case.held(case.seen);
        let Rect { x, y, width, height } = case.area;
        let points = [0.01, 0.1, 0.3, 0.45, 0.6, 0.8, 0.95, 0.99];
        let points = points.iter().flat_map(|across| points.iter().map(move |down| (*across, *down)));
        let mut all = case.places(case.seen);
        let below =
            points.map(|(across, down)| (f32::from(x) + f32::from(width) * across, f32::from(y) + f32::from(height) * down));
        let nowhere = Row { left: 0., top: 0., right: 0., bottom: 0., tabs: &[] };
        all.extend(below.filter_map(|at| held.under(at, &nowhere)));
        for place in all {
            let (room, saved) = match held.landing(place) {
                Ok(Landing { layout, room, .. }) => (room, Some(layout)),
                Err(Refusal::NoRoom(room)) => (Some(room), None),
                Err(_) => continue,
            };
            let after = case.after(place);
            let said = format!("seed {seed}, {place:?}");
            pins += usize::from(after.tabs.iter().any(|tab| tab.pinned));
            assert!(saved.as_ref().is_none_or(|saved| *saved == after), "{said}");
            let Place::Beside(..) = place else {
                assert_eq!(room, None, "{said}");
                continue;
            };
            let held_panes: Vec<PaneId> = match case.what {
                Panes::One(pane) => vec![pane],
                Panes::Tab(pane) => {
                    let tab = case.layout.tabs.iter().find(|tab| tab.root.leaf(pane).is_some()).unwrap();
                    tab.root.leaves().into_iter().map(|(pane, _)| pane).collect()
                }
            };
            // What lands is in front.
            let drawn = places(after.active().unwrap(), case.area);
            let rooms: Vec<Rect> = drawn.iter().filter(|(pane, _)| held_panes.contains(pane)).map(|(_, r)| *r).collect();
            let edges = |r: &Rect| [r.x, r.y, r.x + r.width, r.y + r.height];
            let least = |at: usize| rooms.iter().map(|r| edges(r)[at]).min().unwrap();
            let most = |at: usize| rooms.iter().map(|r| edges(r)[at]).max().unwrap();
            assert_eq!(edges(&room.unwrap()), [least(0), least(1), most(2), most(3)], "{said}");
            let small =
                |r: &Rect| f32::from(r.width) < LEAST_PANE.0 * case.scale || f32::from(r.height) < LEAST_PANE.1 * case.scale;
            assert!(saved.is_none() || !rooms.iter().any(small), "{said}");
            assert!(saved.is_some() || drawn.iter().any(|(_, r)| small(r)), "{said}");
            if saved.is_some() { landed += 1 } else { refused += 1 }
        }
    }
    assert!(landed > 1_500 && refused > 1_500 && pins > 1_000, "{landed} landed, {refused} refused, {pins} with pins");
}

/// AC-8: from wherever the arrows lead they lead to every landing in the tab that is looked at and
/// in the row, and with Page Up and Page Down to those of all tabs.
#[test]
fn ac_8_the_keys_reach_every_landing_from_every_place() {
    type At = (usize, Option<Place>);
    let (mut most, mut nowhere) = (0, 0);
    for seed in 1..=100 {
        let case = Case::new(seed);
        let mut states: Vec<At> = vec![(case.seen, None)];
        let (mut arrows, mut keys): (Vec<Vec<usize>>, Vec<Vec<usize>>) = (Vec::new(), Vec::new());
        let mut next = 0;
        while let Some((seen, at)) = states.get(next).copied() {
            next += 1;
            let held = case.held(seen);
            let mut leads_to = |step: Option<Step>| {
                let step = step?;
                if let Err(why @ (Refusal::Here | Refusal::Nothing)) = held.landing(step.place) {
                    // Only a tab that is looked at itself is shown where it is.
                    assert!(why == Refusal::Here && case.layout.tabs[step.seen].root.leaf(first(case.what)).is_some());
                }
                let state = (step.seen, Some(step.place));
                let known = states.iter().position(|s| *s == state);
                Some(known.unwrap_or_else(|| {
                    states.push(state);
                    states.len() - 1
                }))
            };
            let by_arrow: Vec<usize> = SIDES.iter().filter_map(|side| leads_to(held.arrow(at, *side))).collect();
            let by_page = [true, false].into_iter().filter_map(|down| leads_to(held.page(down)));
            keys.push(by_page.chain(by_arrow.iter().copied()).collect());
            arrows.push(by_arrow);
        }
        most = most.max(states.len());
        let reached = |ways: &[Vec<usize>], from: usize| {
            let mut seen = vec![from];
            let mut next = 0;
            while let Some(at) = seen.get(next).copied() {
                next += 1;
                for to in &ways[at] {
                    if !seen.contains(to) {
                        seen.push(*to);
                    }
                }
            }
            let place = |at: &usize| states[*at].1.filter(|p| !matches!(case.held(0).landing(*p), Err(Refusal::Here)));
            seen.iter().filter_map(place).map(|place| case.after(place)).collect::<Vec<_>>()
        };
        let somewhere = (0..case.layout.tabs.len()).flat_map(|tab| case.places(tab));
        let somewhere = somewhere.into_iter().any(|place| case.held(0).landing(place).is_ok());
        assert_eq!(case.held(case.seen).could_land(), somewhere, "seed {seed}");
        nowhere += usize::from(!somewhere);
        let of_tab: Vec<Vec<Layout>> = (0..case.layout.tabs.len()).map(|tab| case.results(tab)).collect();
        for from in 0..states.len() {
            let said = || format!("seed {seed}, from {:?}", states[from]);
            let by_arrows = reached(&arrows, from);
            assert!(of_tab[states[from].0].iter().all(|one| by_arrows.contains(one)), "{}", said());
            let by_keys = reached(&keys, from);
            assert!(of_tab.iter().flatten().all(|one| by_keys.contains(one)), "{}", said());
        }
    }
    assert!(most > 40 && nowhere > 0, "{most}, {nowhere}");
}

fn first(what: Panes) -> PaneId {
    let (Panes::One(pane) | Panes::Tab(pane)) = what;
    pane
}
