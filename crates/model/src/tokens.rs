//! What the agents used, as the page of the usage shows it (`adapter-21`).
use weavr_client::{DayTokens, EntryTokens};
use weavr_types::Tokens;

/// All of these days.
pub fn sum<'a>(days: impl IntoIterator<Item = &'a DayTokens>) -> Tokens {
    let models = days.into_iter().flat_map(|day| &day.models);
    models.fold(Tokens::default(), |sum, one| sum.plus(one.tokens))
}

/// What was written and answered. The cache is apart: it is mostly the same text read again (T-4).
pub fn own(tokens: &Tokens) -> u64 {
    tokens.input.saturating_add(tokens.output)
}

pub fn cache(tokens: &Tokens) -> u64 {
    tokens.cache_read.saturating_add(tokens.cache_written)
}

/// Each of the last `many` days, the oldest first, also those on which nothing was used.
pub fn by_day(entries: &[EntryTokens], today: i64, many: u16) -> Vec<(i64, Tokens)> {
    let of = |day: i64| {
        let days = entries.iter().flat_map(|one| &one.days);
        (day, sum(days.filter(|one| one.day == day)))
    };
    (today - i64::from(many) + 1..=today).map(of).collect()
}

/// The models of an entry, the one that used most first.
pub fn models(entry: &EntryTokens) -> Vec<&str> {
    let mut all: Vec<(&str, u64)> = Vec::new();
    for one in entry.days.iter().flat_map(|day| &day.models).filter(|one| !one.model.is_empty()) {
        match all.iter_mut().find(|(name, _)| *name == one.model) {
            Some((_, sum)) => *sum = sum.saturating_add(own(&one.tokens)),
            None => all.push((&one.model, own(&one.tokens))),
        }
    }
    all.sort_by_key(|(_, sum)| std::cmp::Reverse(*sum));
    all.into_iter().map(|(name, _)| name).collect()
}

/// A number with at most three signs, and the word of the catalog that it stands in.
pub fn short(number: u64) -> (String, &'static str) {
    let steps = [(1_000_000_000, "tokens.billion"), (1_000_000, "tokens.million"), (1_000, "tokens.thousand")];
    for (of, word) in steps {
        // What is rounded up to the next one is written as that: no "1000 M".
        let tenths = (u128::from(number) * 10 + of / 2) / of;
        if tenths >= 10 && (number >= of as u64 || tenths * of >= of * 10) {
            return match tenths {
                10..100 if !tenths.is_multiple_of(10) => (format!("{}.{}", tenths / 10, tenths % 10), word),
                _ => (((u128::from(number) + of / 2) / of).to_string(), word),
            };
        }
    }
    (number.to_string(), "tokens.plain")
}

#[cfg(test)]
mod tests {
    use weavr_client::ModelTokens;

    use super::*;

    fn day(day: i64, model: &str, output: u64) -> DayTokens {
        let tokens = Tokens { input: 1, output, cache_read: 1000, cache_written: 5 };
        DayTokens { day, models: vec![ModelTokens { model: model.into(), tokens }] }
    }

    #[test]
    fn numbers_are_short() {
        for (number, text, word) in [
            (0, "0", "tokens.plain"),
            (949, "949", "tokens.plain"),
            (1_000, "1", "tokens.thousand"),
            (1_250, "1.3", "tokens.thousand"),
            (41_400, "41", "tokens.thousand"),
            (999_900, "1", "tokens.million"),
            (1_269_540, "1.3", "tokens.million"),
            (433_706_992, "434", "tokens.million"),
            (2_040_000_000, "2", "tokens.billion"),
            (u64::MAX, "18446744074", "tokens.billion"),
        ] {
            assert_eq!(short(number), (text.to_owned(), word), "{number}");
        }
    }

    #[test]
    fn every_day_has_its_place_and_the_cache_is_apart() {
        let one = EntryTokens { days: vec![day(8, "a", 9), day(10, "b", 99)], ..EntryTokens::default() };
        let two = EntryTokens { days: vec![day(1, "a", 7), day(10, "b", 1)], ..EntryTokens::default() };
        let days = by_day(&[one.clone(), two], 10, 3);
        let numbers: Vec<_> = days.iter().map(|(day, sum)| (*day, own(sum), cache(sum))).collect();
        assert_eq!(numbers, [(8, 10, 1005), (9, 0, 0), (10, 102, 2010)]);
        assert_eq!(models(&one), ["b", "a"]);
    }
}
