use weavr_app_model::search::{fold, rank, score};

fn matches(query: &str, text: &str) -> bool {
    score(query, text, "").is_some()
}

#[test]
fn turkish_letters_are_found_without_them() {
    assert_eq!(fold("Paylaş İSTANBUL ığdır ÇÖĞÜŞ"), "paylas istanbul igdir cogus");
    assert!(matches("paylas", "Bu terminali paylaş…"));
    assert!(matches("ışık", "isik"));
}

#[test]
fn every_word_must_match() {
    assert!(matches("term new", "New terminal…"));
    assert!(!matches("term old", "New terminal…"));
    assert!(matches("", "anything"));
}

/// Letters that only stand somewhere in it, in this order, are chance: Enter would do it.
#[test]
fn scattered_letters_are_no_match() {
    assert!(!matches("theme", "Close the pane (program keeps running)"));
    assert!(!matches("claim", "c-l-a-i-m"));
}

#[test]
fn better_places_come_first_and_equal_ones_keep_their_order() {
    let items = [("Reclaim", ""), ("Take", "own claim"), ("Open Claim", ""), ("Claim it", ""), ("Claim too", "")];
    let found: Vec<&str> = rank("claim", items.iter().copied(), |i| *i).map(|i| i.0).collect();
    assert_eq!(found, ["Claim it", "Claim too", "Open Claim", "Reclaim", "Take"]);
}

/// Other words for the same thing are found by their beginning, also beside a word of its name.
#[test]
fn other_words_count_from_their_beginning() {
    assert!(score("kil", "End the program…", "kill stop").is_some());
    assert!(score("kill prog", "End the program…", "kill stop").is_some());
    assert!(score("ill", "End the program…", "kill stop").is_none());
}
