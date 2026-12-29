//! `arrange-7`: what the icon of the app says about the agents (3.2, 3.3) and the picture with the
//! number.
#![allow(clippy::unwrap_used)]
use weavr_app_model::taskbar::{BACK, DIGITS, Look, RING, Strip, Wanted, label, look, picture};
use weavr_app_model::theme::contrast;
use weavr_app_model::watch::Mark;

const BOTH: Wanted = Wanted { working: true, finished: true };

fn of(marks: &[Mark], in_front: bool, wanted: Wanted) -> (Strip, usize) {
    // A shell among them has no mark.
    let Look { strip, finished } = look(marks.iter().copied().map(Some).chain([None]), in_front, wanted);
    (strip, finished)
}

#[test]
fn ac_3_waiting_wins_over_working_and_whatever_runs_counts_as_working() {
    use Mark::*;
    assert_eq!(of(&[], false, BOTH), (Strip::None, 0));
    for works in [Working, Thinking, Tool, Background] {
        assert_eq!(of(&[works], false, BOTH), (Strip::Working, 0), "{works:?}");
        assert_eq!(of(&[Waiting, works], false, BOTH), (Strip::Waiting, 0), "{works:?}");
        assert_eq!(of(&[works, Done, Waiting], false, BOTH), (Strip::Waiting, 1), "{works:?}");
    }
    assert_eq!(of(&[Done, Done, Working], false, BOTH), (Strip::Working, 2));
    assert_eq!(of(&[Done], false, BOTH), (Strip::None, 1), "what has finished does not work");
}

#[test]
fn ac_3_in_front_only_the_number_stays_and_each_has_its_switch() {
    let marks = [Mark::Working, Mark::Waiting, Mark::Done];
    assert_eq!(of(&marks, true, BOTH), (Strip::None, 1));
    assert_eq!(of(&marks, false, Wanted { working: false, ..BOTH }), (Strip::None, 1));
    assert_eq!(of(&marks, false, Wanted { finished: false, ..BOTH }), (Strip::Waiting, 0));
    assert_eq!(of(&marks, false, Wanted { working: false, finished: false }), (Strip::None, 0));
}

#[test]
fn ac_5_the_number_is_one_digit() {
    let labels = [0, 1, 9, 10, 250].map(label);
    assert_eq!(labels, [None, Some("1".into()), Some("9".into()), Some("9+".into()), Some("9+".into())]);
}

#[test]
fn ac_5_every_number_has_a_picture_of_its_own_in_every_size() {
    for size in [16, 20, 24, 28, 32] {
        let all: Vec<_> = (1..=10).map(|n| picture(n, size).unwrap()).collect();
        assert!(all.iter().all(|one| one.len() == (size * size * 4) as usize), "{size}");
        for (n, one) in all.iter().enumerate() {
            // 3 and 8 are the nearest: at 16 pixels two short pieces of a line are all there is.
            for (m, other) in all.iter().enumerate().skip(n + 1) {
                let differ = one.chunks(4).zip(other.chunks(4)).filter(|(a, b)| a[0].abs_diff(b[0]) > 96).count();
                assert!(differ * 32 >= (size * size) as usize, "{size}: {} and {} differ in {differ}", n + 1, m + 1);
            }
        }
        assert_eq!(picture(10, size), picture(11, size));
    }
    assert_eq!(picture(0, 16), None);
}

/// The taskbar of Windows is nearly white or nearly black.
#[test]
fn ac_5_it_can_be_read_on_a_light_and_a_dark_taskbar() {
    assert!(contrast(DIGITS, BACK) >= 4.5);
    assert!(contrast(BACK, 0xEEEEEE) >= 3. && contrast(RING, 0x1C1C1C) >= 3.);
    let one = picture(1, 32).unwrap();
    let at = |x: usize, y: usize| <[u8; 4]>::try_from(&one[(y * 32 + x) * 4..][..4]).unwrap();
    assert_eq!(at(0, 0)[3], 0, "the corners are empty");
    let whole = |colour: u32| [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8, 255];
    assert_eq!((at(16, 1), at(16, 4), at(16, 16)), (whole(RING), whole(BACK), whole(DIGITS)));
}
