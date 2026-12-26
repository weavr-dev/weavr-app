//! The emojis that are offered (`conversation-5`, W-3, D-5).
#![allow(clippy::unwrap_used)]
use std::collections::BTreeSet;

use weavr_app_model::emojis::{KINDS, LAST_USED, Shelf, Step, all, known, shelves, step, used};
use weavr_app_model::text::{Lang, Texts, printable};
use weavr_app_model::writing::after;

/// D-5: what the cleaning of texts takes out is not offered, and each is one sign.
#[test]
fn every_one_arrives_as_it_was_written() {
    for emoji in all() {
        let sign = emoji.sign;
        assert_eq!(weavr_types::shown_text(sign), sign, "{}", emoji.name(Lang::En));
        assert_eq!(printable(sign), sign);
        assert_eq!(after(sign, 0), sign.len(), "{sign} is one sign");
        let hides = |c: char| c == '\u{200d}' || ('\u{e0000}'..='\u{e007f}').contains(&c);
        assert!(!sign.chars().any(hides), "{sign}");
        // Windows draws the two letters of a country, not its flag.
        assert!(!sign.chars().any(|c| ('\u{1f1e6}'..='\u{1f1ff}').contains(&c)), "{sign}");
    }
}

#[test]
fn every_one_has_a_name_of_its_own_in_both_languages() {
    assert!((250..400).contains(&all().len()), "{}", all().len());
    let signs: BTreeSet<_> = all().iter().map(|e| e.sign).collect();
    assert_eq!(signs.len(), all().len());
    for lang in [Lang::En, Lang::Tr] {
        let names: BTreeSet<_> = all().iter().map(|e| e.name(lang)).collect();
        assert_eq!(names.len(), all().len(), "{lang:?}");
        assert!(!names.contains(""));
        let texts = Texts::new(lang);
        assert!(KINDS.iter().all(|kind| texts.has(kind)), "{lang:?}");
    }
    // They were not harmed on their way into this file.
    for (name, sign) in [("rocket", "\u{1f680}"), ("red heart", "\u{2764}\u{fe0f}"), ("thumbs up", "\u{1f44d}")] {
        assert_eq!(all().iter().find(|e| e.name(Lang::En) == name).unwrap().sign, sign);
    }
}

#[test]
fn they_stand_by_kind() {
    let kinds: Vec<_> = all().iter().map(|e| e.kind).collect();
    let mut once = kinds.clone();
    once.dedup();
    assert_eq!(once, KINDS, "each kind once, in this order");
}

/// The last ones, for the next window: the newest first, each once, and nothing that is none.
#[test]
fn those_used_last_come_first() {
    let mut last = Vec::new();
    for sign in ["🚀", "❤️", "🚀"] {
        used(&mut last, sign);
    }
    assert_eq!(last, ["🚀", "❤️"]);
    all().iter().take(40).for_each(|e| used(&mut last, e.sign));
    assert!(last.len() <= 20 && last[0] == all()[39].sign, "{}", last.len());
    assert!(known("❤️").is_some() && known("<b>").is_none());
}

/// The picker: the ones used last, then each kind; for a search only what fits, the best first.
#[test]
fn the_picker_has_the_last_ones_first_and_then_each_kind() {
    let last = ["🚀".to_owned(), "gone".to_owned(), "❤️".to_owned()];
    let whole = shelves("", &last, Lang::En);
    assert_eq!(whole.iter().map(|s| s.heading.unwrap()).collect::<Vec<_>>(), [&[LAST_USED][..], &KINDS[..]].concat());
    assert_eq!(whole[0].emojis.iter().map(|e| e.sign).collect::<Vec<_>>(), ["🚀", "❤️"], "one that is not known is left out");
    assert_eq!(whole[1..].iter().map(|s| s.emojis.len()).sum::<usize>(), all().len());
    assert_eq!(shelves(" ", &[], Lang::En)[0].heading, Some(KINDS[0]), "nothing was used yet");
    let found = shelves("rocket", &last, Lang::En);
    assert_eq!((found.len(), found[0].heading, found[0].emojis[0].sign), (1, None, "🚀"));
    assert!(shelves("qqq", &last, Lang::En).is_empty());
}

/// AC-11: each can be reached with the arrows, over the headings.
#[test]
fn arrows_go_over_the_picker_as_the_eye_does() {
    let shelf = |n: usize| Shelf { heading: None, emojis: all().iter().take(n).collect() };
    // 0 1 2 | 3 4 | 5 6 7 / 8
    let all = [shelf(3), shelf(2), shelf(4)];
    let go = |at, how| step(&all, 3, at, how);
    assert_eq!([go(0, Step::Left), go(0, Step::Right), go(2, Step::Right), go(8, Step::Right)], [0, 1, 3, 8]);
    assert_eq!([go(2, Step::Down), go(4, Step::Down), go(5, Step::Down), go(7, Step::Down)], [4, 6, 8, 8]);
    assert_eq!([go(8, Step::Up), go(7, Step::Up), go(3, Step::Up), go(1, Step::Up)], [5, 4, 0, 1]);
    assert_eq!(step(&[], 3, 4, Step::Down), 0);
}
