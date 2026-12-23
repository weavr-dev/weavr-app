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
/// inside, 3 its letters come in this order.
fn place(word: &str, text: &str) -> Option<u8> {
    let Some(at) = text.find(word) else {
        let mut letters = text.chars();
        return word.chars().all(|c| letters.any(|l| l == c)).then_some(3);
    };
    if at == 0 {
        return Some(0);
    }
    let starts = |i: usize| !text[..i].chars().next_back().is_some_and(char::is_alphanumeric);
    Some(if text.match_indices(word).any(|(i, _)| starts(i)) { 1 } else { 2 })
}

fn score(query: &str, text: &str) -> Option<u8> {
    let (query, text) = (fold(query), fold(text));
    // One letter in the right order says nothing about a long text.
    let word = |w: &str| place(w, &text).filter(|p| *p < 3 || w.chars().count() > 1);
    query.split_whitespace().map(word).try_fold(0, |worst, p| Some(worst.max(p?)))
}

/// Whether every typed word is found in `text`.
pub fn matches(query: &str, text: &str) -> bool {
    score(query, text).is_some()
}

/// The items that match, best first; equal ones keep their order.
pub fn rank<T>(query: &str, items: impl Iterator<Item = T>, text: impl Fn(&T) -> &str) -> impl Iterator<Item = T> {
    let mut found: Vec<(u8, T)> = items.filter_map(|i| Some((score(query, text(&i))?, i))).collect();
    found.sort_by_key(|(score, _)| *score);
    found.into_iter().map(|(_, item)| item)
}
