use weavr_app_model::search::{fold, matches, rank};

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

#[test]
fn better_places_come_first_and_equal_ones_keep_their_order() {
    let items = ["Reclaim", "Open Claim", "Claim it", "c-l-a-i-m", "Claim too"];
    let found: Vec<&str> = rank("claim", items.iter().copied(), |s| s).collect();
    assert_eq!(found, ["Claim it", "Claim too", "Open Claim", "Reclaim", "c-l-a-i-m"]);
}
