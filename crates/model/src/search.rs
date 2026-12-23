//! Finding things by typing part of their name.

/// Lower case, with Turkish letters as their plain relatives, so that `paylas` finds `Paylaş`.
pub fn fold(text: &str) -> String {
    let plain = |c: char| match c {
        'ı' | 'I' | 'İ' => 'i',
        'ş' | 'Ş' => 's',
        'ğ' | 'Ğ' => 'g',
        'ü' | 'Ü' => 'u',
        'ö' | 'Ö' => 'o',
        'ç' | 'Ç' => 'c',
        other => other,
    };
    text.chars().map(plain).flat_map(char::to_lowercase).collect()
}

/// How well one typed word fits: 0 the text starts with it, 1 a word starts with it, 2 it is
/// inside. Letters that only come in this order are no match: Enter would do what nobody meant.
fn place(word: &str, text: &str) -> Option<u8> {
    let at = text.find(word)?;
    if at == 0 {
        return Some(0);
    }
    let starts = |i: usize| !text[..i].chars().next_back().is_some_and(char::is_alphanumeric);
    Some(if text.match_indices(word).any(|(i, _)| starts(i)) { 1 } else { 2 })
}

/// How well what was typed fits, less is better: every word of it is in `text`, or is the
/// beginning of one of the other `words` for the same thing (3). `None`: it does not.
pub fn score(query: &str, text: &str, words: &str) -> Option<u8> {
    let (query, text, words) = (fold(query), fold(text), fold(words));
    let other = |w: &str| words.split_whitespace().any(|word| word.starts_with(w)).then_some(3);
    query.split_whitespace().map(|w| place(w, &text).or_else(|| other(w))).try_fold(0, |worst, p| Some(worst.max(p?)))
}

/// The items that match, best first; equal ones keep their order. `text` gives what an item is
/// called, and other words for it.
pub fn rank<T>(query: &str, items: impl Iterator<Item = T>, text: impl Fn(&T) -> (&str, &str)) -> impl Iterator<Item = T> {
    let fits = |item: T| {
        let (name, words) = text(&item);
        Some((score(query, name, words)?, item))
    };
    let mut found: Vec<(u8, T)> = items.filter_map(fits).collect();
    found.sort_by_key(|(score, _)| *score);
    found.into_iter().map(|(_, item)| item)
}
