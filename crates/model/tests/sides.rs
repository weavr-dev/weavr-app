//! `arrange-4`: three sides that parts share, and what is left for the terminals.
#![allow(clippy::unwrap_used, clippy::panic)]
use weavr_app_model::design::{self, LEAST_HIGH, PANEL_STRIP, Room, dock};
use weavr_app_model::places::{LEAST_COLUMN, LEAST_MAIN, column_width, strip_width};
use weavr_app_model::settings::Strip;
use weavr_app_model::sides::{LEAST_LONG, LOW_STRIP, NARROW, Part, Rooms, Side, Signs, Stand, What, rooms, shares_at, side_at};

const SIDES: [Side; 3] = [Side::Left, Side::Right, Side::Bottom];
const FORMS: [Strip; 3] = [Strip::Icons, Strip::Names, Strip::Hidden];
const HEAD: f32 = 44.;
/// The list is not the first one that is given: that it comes first at its side is not by chance.
const LIST: usize = 1;

fn part(what: What, side: Side, small: bool, beside: (f32, f32), below: (f32, f32)) -> Part {
    let (size, least) = if side == Side::Bottom { below } else { beside };
    Part { what, side, small, size, least, share: None }
}

/// The messages, the list and two panels, at every side, open and small.
fn divisions(form: Strip) -> Vec<Vec<Part>> {
    let one = |n: usize| (SIDES[n % 3], n >= 3);
    let division = |n: usize| {
        let [messages, list, first, second] = [n % 6, n / 6 % 6, n / 36 % 6, n / 216].map(one);
        vec![
            part(What::Other, messages.0, messages.1, (340., 280.), (210., 120.)),
            part(What::List(form), list.0, list.1, (268., 212.), (240., 140.)),
            part(What::Other, first.0, first.1, (320., 160.), (160., 48.)),
            part(What::Other, second.0, second.1, (501., 160.), (301., 48.)),
        ]
    };
    (0..1296).map(division).collect()
}

fn right(r: Room) -> f32 {
    r.x + r.width
}

fn bottom(r: Room) -> f32 {
    r.y + r.height
}

fn open(stand: &Stand) -> Option<Room> {
    if let Stand::Open(room) = stand { Some(*room) } else { None }
}

fn strip(rooms: &Rooms, side: Side) -> Option<&Signs> {
    rooms.strips.iter().find(|signs| signs.side == side)
}

/// Which parts are open at a side, the list first.
fn opened(parts: &[Part], rooms: &Rooms, side: Side) -> Vec<usize> {
    in_order(parts, side, |at| open(&rooms.parts[at]).is_some())
}

fn in_order(parts: &[Part], side: Side, wanted: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut order = vec![LIST];
    order.extend((0..parts.len()).filter(|at| *at != LIST));
    order.into_iter().filter(|at| parts[*at].side == side && wanted(*at)).collect()
}

/// AC-1: no two rooms overlap, and together they fill the window.
#[test]
fn ac_1_no_two_rooms_overlap() {
    let mut most = 0;
    for form in FORMS {
        for parts in divisions(form) {
            for (width, height) in [(559., 480.), (560., 400.), (900., 500.), (1281., 721.), (1920., 1080.), (2560., 1440.)] {
                let all = rooms(&parts, width, height, HEAD);
                let mut stand: Vec<Room> = all.parts.iter().filter_map(open).collect();
                stand.extend(all.strips.iter().map(|signs| signs.room));
                stand.extend([all.head, all.main]);
                let said = || format!("{width} by {height}, {parts:?}: {all:?}");
                for (at, a) in stand.iter().enumerate() {
                    assert!(a.width > 0. && a.height > 0., "{}", said());
                    assert!(a.x >= 0. && a.y >= 0. && right(*a) <= width && bottom(*a) <= height, "{}", said());
                    let over = |b: &Room| a.x < right(*b) && b.x < right(*a) && a.y < bottom(*b) && b.y < bottom(*a);
                    assert!(!stand[at + 1..].iter().any(over), "{}", said());
                }
                // Nothing lies over another and nothing is outside, so an equal area leaves no gap.
                assert_eq!(stand.iter().map(|r| r.width * r.height).sum::<f32>(), width * height, "{}", said());
                most = most.max(stand.len());
            }
        }
    }
    assert_eq!(most, 6, "four parts, the title bar and the terminals");
}

/// AC-1: the shares and the order of 3.1, in a window with room for everything.
#[test]
fn ac_1_shares_and_order_are_those_of_the_spec() {
    let (width, height) = (2560., 1440.);
    let mut shared = 0;
    for form in FORMS {
        for parts in divisions(form) {
            let all = rooms(&parts, width, height, HEAD);
            let said = || format!("{parts:?}: {all:?}");
            let list = parts[LIST];
            let list_seen = !list.small || form != Strip::Hidden;
            for (stand, part) in all.parts.iter().zip(&parts) {
                assert_eq!(*stand == Stand::Small, part.small, "{}", said());
                assert_ne!(*stand, Stand::NoRoom, "{}", said());
            }
            for side in SIDES {
                // The strip: as wide as a sign, at the edge, with the small ones, the list first.
                let signs = in_order(&parts, side, |at| parts[at].small && (at != LIST || form != Strip::Hidden));
                let names = form == Strip::Names && signs.first() == Some(&LIST);
                let thick = match side {
                    _ if signs.is_empty() => 0.,
                    Side::Bottom => 38.,
                    _ if names => strip_width(Strip::Names),
                    _ => 46.,
                };
                let begins = if side == Side::Left && list.side == Side::Left && list_seen { 0. } else { HEAD };
                let main = all.main;
                let (from, long) = match side {
                    Side::Bottom => (main.x, main.width),
                    _ => (begins, height - begins),
                };
                assert_eq!(strip(&all, side).map(|s| s.parts.clone()).unwrap_or_default(), signs, "{}", said());
                if let Some(strip) = strip(&all, side) {
                    let room = match side {
                        Side::Left => Room { x: 0., y: from, width: thick, height: long },
                        Side::Right => Room { x: width - thick, y: from, width: thick, height: long },
                        Side::Bottom => Room { x: from, y: height - thick, width: long, height: thick },
                    };
                    assert_eq!(strip.room, room, "{}", said());
                }
                // The open ones: as wide as the widest, three shares for the list and two for others.
                let here = opened(&parts, &all, side);
                let wide = here.iter().map(|at| parts[*at].size).fold(0., f32::max);
                let taken = match side {
                    Side::Left => main.x,
                    Side::Right => width - right(main),
                    Side::Bottom => height - bottom(main),
                };
                assert_eq!(taken, thick + wide, "{}", said());
                let shares = |at: &usize| if *at == LIST { 3. } else { 2. };
                let every: f32 = here.iter().map(shares).sum();
                let mut next = from;
                for at in &here {
                    let room = open(&all.parts[*at]).unwrap();
                    let (across, thick_at, start, len) = match side {
                        Side::Left => (room.width, room.x, room.y, room.height),
                        Side::Right => (room.width, right(main), room.y, room.height),
                        Side::Bottom => (room.height, bottom(main), room.x, room.width),
                    };
                    assert_eq!(across, wide, "{}", said());
                    let inner = match side {
                        Side::Left => thick,
                        Side::Right => room.x,
                        Side::Bottom => room.y,
                    };
                    assert_eq!(thick_at, inner, "{}", said());
                    assert_eq!(start, next, "{}", said());
                    assert!((len - long * shares(at) / every).abs() <= 1., "{}", said());
                    next += len;
                }
                assert!(here.is_empty() || next == from + long, "{}", said());
                shared += usize::from(here.len() > 1);
            }
            let from = if list.side == Side::Left && list_seen { all.main.x } else { 0. };
            assert_eq!(all.head, Room { x: from, y: 0., width: width - from, height: HEAD }, "{}", said());
        }
    }
    assert!(shared > 1_000, "{shared}");
}

/// AC-2: while a part is open the terminals have what they need, in every window. Signs stay also
/// where even they leave less.
#[test]
fn ac_2_the_terminals_keep_what_they_need() {
    let (mut by_itself, mut less) = (0, 0);
    for form in FORMS {
        for parts in divisions(form) {
            for width in (560..=2560).step_by(80) {
                for height in [300., 420., 560., 900.] {
                    let all = rooms(&parts, width as f32, height, HEAD);
                    let said = || format!("{width} by {height}, {parts:?}: {all:?}");
                    let is_open = |side| !opened(&parts, &all, side).is_empty();
                    let beside = is_open(Side::Left) || is_open(Side::Right);
                    assert!(all.main.width >= LEAST_MAIN || !beside, "{}", said());
                    assert!(all.main.height >= LEAST_HIGH || !is_open(Side::Bottom), "{}", said());
                    // Parts at one side become small together, those at the left after those at the right.
                    for side in SIDES {
                        let ones = in_order(&parts, side, |at| !parts[at].small);
                        let gone = ones.iter().filter(|at| all.parts[**at] == Stand::NoRoom).count();
                        assert!(gone == 0 || gone == ones.len(), "{}", said());
                        assert!(gone == 0 || side != Side::Left || !is_open(Side::Right), "{}", said());
                        by_itself += gone;
                        let signs =
                            in_order(&parts, side, |at| open(&all.parts[at]).is_none() && (at != LIST || form != Strip::Hidden));
                        assert_eq!(strip(&all, side).map(|s| s.parts.clone()).unwrap_or_default(), signs, "{}", said());
                    }
                    less += usize::from(all.main.width < LEAST_MAIN);
                }
            }
        }
    }
    assert!(by_itself > 10_000 && less > 0, "{by_itself} small by themselves, {less} with less room");
}

/// AC-2: a window that grows opens parts and closes none, until all are as their owner left them.
#[test]
fn ac_2_all_are_as_before_when_the_window_has_grown() {
    for form in FORMS {
        for parts in divisions(form) {
            for grows in [|by: f32| (by, 1440.), |by: f32| (2560., by - 260.)] {
                let mut before: Vec<bool> = vec![false; parts.len()];
                for by in (560..=2560).step_by(50) {
                    let (width, height) = grows(by as f32);
                    let all = rooms(&parts, width, height, HEAD);
                    let now: Vec<bool> = all.parts.iter().map(|stand| open(stand).is_some()).collect();
                    let closed = before.iter().zip(&now).any(|(before, now)| *before && !now);
                    assert!(!closed, "{width} by {height}, {parts:?}: {all:?}");
                    before = now;
                }
                let left: Vec<bool> = parts.iter().map(|part| !part.small).collect();
                assert_eq!(before, left, "{parts:?}");
            }
        }
    }
}

/// AC-2: one pixel to both sides of each limit.
#[test]
fn ac_2_the_limits_of_the_spec() {
    let list = |side, small| part(What::List(Strip::Icons), side, small, (268., 212.), (240., 140.));
    let panel = |side, small| part(What::Other, side, small, (320., 160.), (160., 48.));
    let (l, r, b) = (Side::Left, Side::Right, Side::Bottom);
    // The parts, whether the width is meant, the limit, and which are open from there on and below it.
    type Limit<'a> = (&'a [Part], bool, f32, &'a [usize], &'a [usize]);
    let table: [Limit; 9] = [
        // At the right first: the left has its whole width until then.
        (&[list(l, false), panel(r, false)], true, 268. + 160. + 480., &[0, 1], &[0]),
        (&[list(l, false), panel(r, false)], true, 212. + 46. + 480., &[0], &[]),
        (&[list(l, false)], true, 212. + 480., &[0], &[]),
        (&[panel(r, false)], true, 160. + 480., &[0], &[]),
        // The strips take room too.
        (&[panel(l, false), panel(l, true)], true, 46. + 160. + 480., &[0], &[]),
        // The one that needs most counts for its side.
        (&[panel(r, false), list(r, false)], true, 212. + 480., &[0, 1], &[]),
        (&[panel(b, false)], false, HEAD + 240. + 48., &[0], &[]),
        (&[panel(b, false), list(b, false)], false, HEAD + 240. + 140., &[0, 1], &[]),
        (&[panel(b, false), panel(b, true)], false, HEAD + 240. + 38. + 48., &[0], &[]),
    ];
    for (parts, wide, limit, enough, short) in table {
        for by in [-1., 0., 1.] {
            let (width, height) = if wide { (limit + by, 900.) } else { (1400., limit + by) };
            let all = rooms(parts, width, height, HEAD);
            let is_open: Vec<usize> = (0..parts.len()).filter(|at| open(&all.parts[*at]).is_some()).collect();
            assert_eq!(is_open, if by < 0. { short } else { enough }, "{limit} and {by}: {all:?}");
        }
    }
}

/// AC-2: below 560 no part has room of its own, and what its owner made small is told apart.
#[test]
fn ac_2_a_narrow_window_has_only_terminals() {
    let parts = [
        part(What::List(Strip::Icons), Side::Left, false, (268., 212.), (240., 140.)),
        part(What::Other, Side::Bottom, true, (320., 160.), (160., 48.)),
    ];
    let narrow = rooms(&parts, NARROW - 1., 700., HEAD);
    assert_eq!(narrow.parts, [Stand::NoRoom, Stand::Small]);
    assert!(narrow.strips.is_empty());
    assert_eq!(narrow.head, Room { x: 0., y: 0., width: 559., height: HEAD });
    assert_eq!(narrow.main, Room { x: 0., y: HEAD, width: 559., height: 700. - HEAD });
    for width in [NARROW, NARROW + 1.] {
        let all = rooms(&parts, width, 700., HEAD);
        assert_eq!(all.parts, [Stand::NoRoom, Stand::Small]);
        assert_eq!(all.main, Room { x: 46., y: HEAD, width: width - 46., height: 700. - HEAD - LOW_STRIP });
    }
}

/// One part alone has the size that it has today, also where the window is too narrow for the size
/// that its owner chose (3.8).
#[test]
fn one_part_alone_has_the_size_of_today() {
    let height = 700.;
    let mut narrowed = 0;
    for width in 700..=1600 {
        let width = width as f32;
        for kept in [None, Some(212), Some(300), Some(480)] {
            // The widest that it may be: how much of that fits is for `rooms` to say.
            let size = kept.map_or(column_width(None, width, false), f32::from);
            let list =
                Part { what: What::List(Strip::Icons), side: Side::Left, small: false, size, least: LEAST_COLUMN, share: None };
            let room = open(&rooms(&[list], width, height, HEAD).parts[0]).unwrap();
            let today = column_width(kept, width, false).min(width - LEAST_MAIN);
            assert_eq!(room, Room { x: 0., y: 0., width: today, height }, "{kept:?} in {width}");
            narrowed += usize::from(today < size);
        }
        for (side, at) in
            [(Side::Left, design::Side::Left), (Side::Right, design::Side::Right), (Side::Bottom, design::Side::Bottom)]
        {
            for size in [160., 320., 900.] {
                let least = f32::from(at.within(0));
                let panel = Part { what: What::Other, side, small: false, size, least, share: None };
                let all = rooms(&[panel], width, height, HEAD);
                let (today, left) = dock(&[(at, size)], width, height - HEAD);
                let below = |r: Room| Room { y: r.y + HEAD, ..r };
                assert_eq!((open(&all.parts[0]), all.main), (today[0].map(below), below(left)), "{side:?} {size} in {width}");
            }
        }
        let small = |side| part(What::Other, side, true, (320., 160.), (160., 48.));
        let all = rooms(&[small(Side::Left), small(Side::Right)], width, height, HEAD);
        let edges: Vec<_> = all.strips.iter().map(|s| (s.room.x, s.room.width)).collect();
        assert_eq!(edges, [(0., PANEL_STRIP), (width - PANEL_STRIP, PANEL_STRIP)]);
        assert_eq!((all.main.x, all.main.width), (PANEL_STRIP, width - 2. * PANEL_STRIP));
    }
    assert!(narrowed > 100, "{narrowed}");
}

/// 3.3: the nearest side within the outer three tenths, just before, at and after them.
#[test]
fn a_part_lands_at_the_nearest_side() {
    let all = [Side::Left, Side::Right, Side::Bottom];
    let list = [Side::Left, Side::Right];
    let table = [
        ((0., 400.), Some(Side::Left), Some(Side::Left)),
        ((300., 400.), Some(Side::Left), Some(Side::Left)),
        ((302., 400.), None, None),
        ((698., 400.), None, None),
        ((701., 400.), Some(Side::Right), Some(Side::Right)),
        ((500., 559.), None, None),
        ((500., 561.), Some(Side::Bottom), None),
        // Near two of them, as a share of the window.
        ((150., 700.), Some(Side::Bottom), Some(Side::Left)),
        ((150., 640.), Some(Side::Left), Some(Side::Left)),
        ((990., 790.), Some(Side::Right), Some(Side::Right)),
        // Outside.
        ((-1., 400.), None, None),
        ((1000., 400.), None, None),
        ((500., 800.), None, None),
        ((100., -1.), None, None),
    ];
    for (at, any, of_list) in table {
        assert_eq!((side_at(at, (1000., 800.), &all), side_at(at, (1000., 800.), &list)), (any, of_list), "{at:?}");
    }
}

/// The line between two parts at one side stands where it was let go, and nothing else moves.
#[test]
fn the_line_between_two_parts_stands_where_it_was_let_go() {
    for side in SIDES {
        let one = |what| part(what, side, false, (320., 160.), (300., 48.));
        let mut parts = vec![one(What::Other), one(What::List(Strip::Icons)), one(What::Other)];
        let place = |parts: &[Part]| rooms(parts, 1920., 1080., HEAD);
        let long = |parts: &[Part], at: usize| {
            let room = open(&place(parts).parts[at]).unwrap();
            if side == Side::Bottom { room.width } else { room.height }
        };
        let (main, list, both) = (place(&parts).main, long(&parts, LIST), long(&parts, 0) + long(&parts, 2));
        for (first, stands) in [(200., 200.), (333., 333.), (-50., LEAST_LONG), (9_000., both - LEAST_LONG)] {
            let (a, b) = shares_at((&parts[0], &parts[2]), both, first);
            (parts[0].share, parts[2].share) = (Some(a), Some(b));
            assert!((long(&parts, 0) - stands).abs() <= 1., "{side:?} {first}: {}", long(&parts, 0));
            assert!((long(&parts, LIST) - list).abs() <= 1., "{side:?} {first}");
            assert_eq!(place(&parts).main, main, "{side:?}: the terminals stay as they are");
        }
    }
}

/// Where there is no room for the least of both, each has a half; nothing chosen leaves no part out.
#[test]
fn a_share_never_takes_a_part_away() {
    let one = part(What::Other, Side::Right, false, (320., 160.), (300., 48.));
    assert_eq!(shares_at((&one, &one), 100., 90.), (2000, 2000));
    let none = Part { share: Some(0), ..one };
    let all = rooms(&[none, one], 1920., 1080., HEAD);
    let [a, b] = [0, 1].map(|at| open(&all.parts[at]).unwrap().height);
    assert_eq!(a, b);
}
