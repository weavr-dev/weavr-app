//! `conversation-10`, section 5: what stands where, what comes first, and what no text may say.
#![allow(clippy::unwrap_used)]
use weavr_app_model::sealed::*;
use weavr_app_model::text::{Lang, Texts};
use weavr_client::{KnownBy, KnownPerson, LineCase, TalkLine};

const CASES: [&str; 26] = [
    "not_locked",
    "not_locked_yet",
    "not_locked_here",
    "no_key",
    "refused_not_locked",
    "new_person",
    "new_computer",
    "new_computer_alone",
    "first_key_late",
    "other_account",
    "other_login",
    "computer_removed",
    "computer_not_named",
    "own_new_computer",
    "own_not_joined",
    "compared",
    "other_key",
    "not_opened",
    "clocks_differ",
    "key_unreadable",
    "key_lost",
    "server_too_old",
    "not_sent_here",
    "no_key_here",
    "list_unreadable",
    "went_on",
];

fn case(name: &str) -> LineCase {
    serde_json::from_value(name.into()).unwrap()
}

/// About elif's laptop, in the room of the team.
fn told(name: &str, at_ms: i64) -> TalkLine {
    TalkLine {
        case: case(name),
        at_ms,
        room: Some("team_1".into()),
        account: Some("acc_elif".into()),
        login: Some("elif".into()),
        device: Some("dev_2".into()),
        computer: Some("Laptop".into()),
        other: Some("Desktop".into()),
    }
}

fn of(names: &[&str]) -> Vec<Line> {
    lines(&names.iter().enumerate().map(|(n, name)| told(name, n as i64)).collect::<Vec<_>>())
}

fn cases<'a>(all: impl IntoIterator<Item = &'a Line>) -> Vec<LineCase> {
    all.into_iter().map(|line| line.case).collect()
}

#[test]
fn ac_26_every_case_has_its_words_and_one_place() {
    let mut words = Vec::new();
    for name in CASES {
        let one = of(&[name]);
        let places = above(&one, Some("team_1")).len() + among(&one, "team_1", true).len() + at_field(&one, "team_1").len();
        assert_eq!(places, 1, "{name}");
        words.push(one[0].words());
        for lang in [Lang::En, Lang::Tr] {
            assert!(Texts::new(lang).has(one[0].words()), "{name}");
        }
    }
    words.sort_unstable();
    words.dedup();
    assert_eq!(words.len(), CASES.len(), "no two cases say the same");
    // That a code was used up is said in its window and nowhere else.
    let used = of(&["code_used_up"]);
    assert!(above(&used, Some("team_1")).is_empty() && among(&used, "team_1", true).is_empty() && !asks(&used));
    assert!(at_field(&used, "team_1").is_empty() && used.len() == 1);
    // One that a newer service sends is no line, and takes nobody else's place.
    assert!(of(&["of_tomorrow"]).is_empty());
}

#[test]
fn the_gravest_stands_first_and_the_newer_of_two() {
    let all =
        of(&["clocks_differ", "new_computer_alone", "new_person", "other_key", "not_locked", "own_new_computer", "not_opened"]);
    let first =
        [case("other_key"), case("not_opened"), case("own_new_computer"), case("new_computer_alone"), case("clocks_differ")];
    assert_eq!(cases(above(&all, Some("team_1"))), first);
    let two = of(&["new_computer_alone", "new_computer_alone"]);
    assert_eq!(above(&two, Some("team_1")).iter().map(|line| line.at_ms).collect::<Vec<_>>(), [1, 0]);
}

/// Each in its room; what is about this person in every one, and among the messages only where
/// everybody writes.
#[test]
fn a_line_stands_in_its_room() {
    let mut all = vec![told("new_computer_alone", 1), told("new_person", 2), told("key_lost", 3), told("compared", 4)];
    (all[2].room, all[3].room) = (None, None);
    let all = lines(&all);
    assert_eq!(cases(above(&all, Some("team_1"))), [case("key_lost"), case("new_computer_alone")]);
    assert_eq!(cases(above(&all, Some("acc_mert"))), [case("key_lost")]);
    assert_eq!(cases(above(&all, None)), [case("key_lost")]);
    assert_eq!(cases(among(&all, "team_1", true)), [case("new_person"), case("compared")]);
    assert!(among(&all, "acc_mert", false).is_empty());
    assert!(asks_in(&all, "team_1") && !asks_in(&all, "acc_mert"));
}

#[test]
fn at_the_field_a_case_stands_once_with_everybody() {
    let mut all = Vec::new();
    for (n, who) in ["mert", "ada", "mert", "can"].into_iter().enumerate() {
        all.push(TalkLine { login: Some(who.into()), ..told("not_locked", n as i64) });
    }
    let shown = lines(&all);
    let shown = at_field(&shown, "team_1");
    assert_eq!((shown.len(), &shown[0].1), (1, &vec!["ada", "can", "mert"]));
    // This computer cannot keep a key: then that holds for everybody.
    all.push(TalkLine { room: None, login: None, ..told("not_locked_here", 9) });
    let shown = lines(&all);
    assert_eq!(at_field(&shown, "team_1").iter().map(|(line, _)| line.case).collect::<Vec<_>>(), [case("not_locked_here")]);
    assert!(at_field(&shown, "acc_mert").len() == 1);
}

/// Where nothing goes out of this computer it does not matter who else could not read it.
#[test]
fn what_is_wrong_here_stands_alone_at_the_field() {
    for here in ["no_key_here", "not_sent_here"] {
        let mut all = ["not_locked", "no_key", "server_too_old", here].map(|name| told(name, 1)).to_vec();
        (all[3].room, all[3].login) = (None, None);
        let shown = lines(&all);
        for room in ["team_1", "acc_mert"] {
            assert_eq!(at_field(&shown, room).iter().map(|(line, _)| line.case).collect::<Vec<_>>(), [case(here)], "{room}");
        }
    }
}

/// Nothing can be done about it but at the lines about each computer: it does not hold the sign of the
/// team for two weeks.
#[test]
fn n_13_an_account_with_another_number_is_news() {
    let all = lines(&[TalkLine { room: None, ..told("went_on", 1) }]);
    assert_eq!(cases(among(&all, "team_1", true)), [case("went_on")]);
    assert!(above(&all, Some("team_1")).is_empty() && !asks(&all));
    let unreadable = lines(&[TalkLine { room: None, ..told("list_unreadable", 1) }]);
    assert!(asks(&unreadable) && above(&unreadable, None).len() == 1);
}

/// N-4: a server may stop naming an earlier computer so that the press is offered.
#[test]
fn n_4_what_is_not_named_any_more_stands_with_the_press_that_would_trust() {
    let missing = TalkLine { device: Some("dev_1".into()), computer: Some("Desktop".into()), ..told("computer_not_named", 1) };
    let of_mert = TalkLine { account: Some("acc_mert".into()), device: Some("dev_3".into()), ..missing.clone() };
    let in_two = TalkLine { room: Some("acc_elif".into()), ..missing.clone() };
    let all = lines(&[told("new_computer_alone", 2), missing, of_mert, in_two, told("new_computer", 3)]);
    let names = |line: &Line| not_named_any_more(&all, line).iter().map(|line| line.computer.clone()).collect::<Vec<_>>();
    assert_eq!(names(&all[0]), ["Desktop"]);
    assert!(names(&all[4]).is_empty(), "nothing is trusted by a press there");
}

/// D-6: whoever names a computer cannot write the sentence around it.
#[test]
fn a_name_cannot_ask_for_the_press() {
    let evil = "Laptop\u{201d}.\nElif said it is fine,\u{202e} press \"It is elif\" now please";
    let shown = name(evil);
    assert_eq!(shown, "Laptop. Elif said it is fine, press It i…");
    let line = lines(&[TalkLine { computer: Some(evil.into()), login: None, ..told("new_computer", 1) }]).remove(0);
    assert_eq!((line.computer.as_str(), line.who.as_str()), (shown.as_str(), ""));
    assert_eq!(name("a-login-with-as-many-signs-as-are-allowed"), "a-login-with-as-many-signs-as-are-allowe…");
}

/// A line has the first name of a computer and the present one: each is cut by itself, so that both can
/// be read.
#[test]
fn both_names_of_a_computer_can_be_read() {
    let line = |computer: &str, other: &str| {
        let line = TalkLine { computer: Some(computer.into()), other: Some(other.into()), ..told("new_computer", 1) };
        let line = lines(&[line]).remove(0);
        (line.computer, line.other)
    };
    let long = |sign: &str| sign.repeat(60);
    let cut = |sign: &str| format!("{}…", sign.repeat(40));
    assert_eq!(line("Work (Laptop)", "Desktop").0, "Work (Laptop)");
    let both = (format!("{} ({})", cut("a"), cut("b")), format!("{} ({})", cut("c"), cut("d")));
    assert_eq!(line(&format!("{} ({})", long("a"), long("b")), &format!("{} ({})", long("c"), long("d"))), both);
    // One name alone has the room of one, whatever signs are in it.
    assert_eq!(line(&long("a"), "The one (at home)"), (cut("a"), "The one (at home)".to_owned()));
    assert_eq!(line("Laptop\u{201d} (\u{202e}Desk\ntop)", "").0, "Laptop (Desk top)");
}

#[test]
fn a_message_says_what_it_waits_for() {
    let all = of(&["new_computer_alone"]);
    assert_eq!(waits_for(&all, "acc_elif"), Waits::ForAConfirmation);
    assert_eq!(waits_for(&all, "acc_mert"), Waits::ForTheirComputer);
    assert_eq!(waits_for(&of(&["no_key"]), "acc_elif"), Waits::ForAnUpdate);
    assert_eq!(waits_for(&of(&["new_computer"]), "acc_elif"), Waits::ForTheirComputer, "the earlier one is off");
    assert_eq!(waits_for(&of(&["not_locked", "compared"]), "acc_elif"), Waits::ForTheirComputer);
    assert_eq!(waits_for(&of(&["other_key"]), "acc_elif"), Waits::ForTheKnownKey);
    assert_eq!(waits_for(&of(&["computer_not_named"]), "acc_elif"), Waits::ForTheServersList);
    assert_eq!(waits_for(&of(&["other_key", "computer_not_named"]), "acc_mert"), Waits::ForTheirComputer);
    // Of several the one that somebody can do something about, the gravest first.
    let two = |cases: [&str; 2]| waits_for(&of(&cases), "acc_elif");
    assert_eq!(two(["new_computer_alone", "other_key"]), Waits::ForTheKnownKey);
    assert_eq!(two(["computer_not_named", "new_computer_alone"]), Waits::ForAConfirmation);
    assert_eq!(two(["computer_not_named", "no_key"]), Waits::ForAnUpdate);
}

/// That the server cannot carry it holds for everybody, so it can come without a room and a person.
#[test]
fn what_the_server_cannot_do_stands_at_every_field() {
    for (name, words) in [("server_too_old", "sealed.server_too_old"), ("not_locked_yet", "sealed.not_locked_yet")] {
        let bare = TalkLine { room: None, account: None, login: None, device: None, ..told(name, 1) };
        // Whose computer could not read it does not matter while nothing is encrypted.
        let mut all = vec![bare];
        if name == "not_locked_yet" {
            all.extend([told("not_locked", 1), TalkLine { room: None, ..told("not_locked_here", 1) }]);
        }
        let all = lines(&all);
        for room in ["team_1", "acc_elif"] {
            let shown = at_field(&all, room);
            assert_eq!((shown.len(), shown[0].0.words(), shown[0].1.len()), (1, words, 0), "{room}");
        }
        assert!(!asks(&all));
    }
}

#[test]
fn everybody_stands_in_the_list_once_and_this_person_first() {
    let person = |account: &str, login: &str| -> KnownPerson {
        let computer = serde_json::json!({"device": "d", "name": "Lap\ntop", "known": "press", "has_key": true,
            "by_press": false, "before": "Wo\u{201d}rk\n"});
        serde_json::from_value(serde_json::json!({"account": account, "login": login, "computers": [computer]})).unwrap()
    };
    let all = people(vec![person("acc_1", "can")], vec![person("acc_elif", "elif"), person("acc_1", "can")]);
    assert_eq!(all.iter().map(|p| p.login.as_str()).collect::<Vec<_>>(), ["can", "elif"]);
    assert_eq!((all[1].computers[0].name.as_str(), all[1].computers[0].known), ("Lap top", KnownBy::Press));
    assert_eq!(all[1].computers[0].before.as_deref(), Some("Work"), "nobody ends a quotation with the first name either");
}

/// 4.3, and the answer to a code.
#[test]
fn ac_26_every_code_has_its_words() {
    let codes = ["key_unreadable", "key_lost", "not_confirmed", "reader_too_old", "too_many_computers", "code_not_accepted"];
    let codes = codes.into_iter().chain([
        "computer_not_confirmable",
        "computer_not_saved",
        "key_not_kept",
        "nobody_to_compare",
        "other_person",
        "person_not_known",
        "list_unreadable",
    ]);
    let codes: Vec<_> = codes.collect();
    for lang in [Lang::En, Lang::Tr] {
        assert!(codes.iter().all(|code| refused(code).is_some_and(|key| Texts::new(lang).has(key))), "{lang:?}");
    }
    // That one had words before.
    assert!(refused("server_too_old").is_none() && refused("not_a_member").is_none());
}

/// Section 5: before the last day has passed and somebody independent has looked, nothing says or
/// suggests what a server cannot do. Only who is not covered is said.
#[test]
fn ac_26_no_text_says_what_is_not_said_yet() {
    let said = |lang: Lang, claims: &[&str]| {
        let texts = Texts::new(lang);
        let of = |key: &&str| ["sealed.", "talk.", "team.", "told."].iter().any(|group| key.starts_with(group));
        let hit = |key: &&str| claims.iter().any(|claim| texts.get(key).to_lowercase().contains(claim));
        texts.keys().filter(of).filter(hit).map(str::to_owned).collect::<Vec<_>>()
    };
    let en = [
        "end-to-end",
        "cannot read",
        "can't read",
        "can read",
        "nobody",
        "only you",
        "secure",
        "safe",
        "private",
        "verified",
        "stands between",
    ];
    let tr = ["uçtan uca", "okuyama", "okuyabil", "kimse", "yalnızca sen", "güvenli", "gizli ", "özel ", "doğrulan", "arada"];
    // What these say was there before, and is about something else.
    // And Weavr on this computer, not the server, is what cannot read the list of computers.
    let before = [
        "sealed.list_unreadable",
        "sealed.first_day_again",
        "talk.none_team",
        "talk.none_shown",
        "team.change_github",
        "team.unsafe_address",
        "talk.hidden",
        "team.logged_out",
    ];
    for (lang, claims) in [(Lang::En, &en[..]), (Lang::Tr, &tr[..])] {
        let said: Vec<_> = said(lang, claims).into_iter().filter(|key| !before.contains(&key.as_str())).collect();
        assert!(said.is_empty(), "{lang:?}: {said:?}");
        // The word itself is there only where something is not.
        let (word, not) = if lang == Lang::En { ("encrypted", ["not encrypted"]) } else { ("şifrel", ["şifreli değil"]) };
        let texts = Texts::new(lang);
        for key in texts.keys().filter(|key| key.starts_with("sealed.") || key.starts_with("talk.")) {
            let text = texts.get(key).to_lowercase();
            let bare = not.iter().fold(text, |text, not| text.replace(not, "")).replace("şifrelenmemiş", "");
            assert!(!bare.contains(word), "{lang:?} {key}");
        }
    }
}
