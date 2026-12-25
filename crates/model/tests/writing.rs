//! What is offered while somebody writes to the team, and what a pick writes (`conversation-5`,
//! W-1 to W-5).
#![allow(clippy::unwrap_used)]
use weavr_app_model::talk::{Message, Person, TeamCommand, called, names};
use weavr_app_model::text::Lang;
use weavr_app_model::writing::{Begun, List, after, before, begun, commands, people, whole, with_sign};
use weavr_client::TalkState;

/// `|` is the cursor.
fn at_cursor(text: &str) -> (String, usize) {
    (text.replacen('|', "", 1), text.find('|').unwrap())
}

fn opens(text: &str) -> Option<(List, String)> {
    let (text, cursor) = at_cursor(text);
    begun(&text, cursor).map(|b| (b.list, b.typed().to_owned()))
}

fn shown(text: &str, cursor: usize) -> String {
    format!("{}|{}", &text[..cursor], &text[cursor..])
}

/// What stands there after a pick made by `how`.
fn picked(text: &str, how: impl Fn(&Begun) -> weavr_app_model::writing::Written) -> String {
    let (text, cursor) = at_cursor(text);
    let written = how(&begun(&text, cursor).unwrap());
    shown(&written.text, written.cursor)
}

fn person(login: &str) -> Person {
    Person { account: format!("acc_{login}"), login: login.into() }
}

fn message(room: &str, text: &str) -> Message {
    Message {
        id: "msg_1".into(),
        team: "team_1".into(),
        room: room.into(),
        login: "can".into(),
        mine: false,
        text: text.into(),
        at_ms: 1,
        unread: true,
        state: TalkState::Sent,
        waits_for: Vec::new(),
    }
}

/// AC-2, the second half, and W-2, W-3.
#[test]
fn a_list_opens_only_at_the_beginning_of_a_word() {
    let is = |list, typed: &str| Some((list, typed.to_owned()));
    assert_eq!(opens("@|"), is(List::People, ""));
    assert_eq!(opens("hi @el|"), is(List::People, "el"));
    assert_eq!(opens("a\n@el|if"), is(List::People, "el"));
    assert_eq!(opens("(@deniz-k|"), is(List::People, "deniz-k"));
    assert_eq!(opens("🎉@el|"), is(List::People, "el"));
    assert_eq!(opens("/|"), is(List::Commands, ""));
    assert_eq!(opens("please /rev|"), is(List::Commands, "rev"));
    assert_eq!(opens(":he|"), is(List::Emojis, "he"));
    assert_eq!(opens("nice :gül|"), is(List::Emojis, "gül"));
    for nothing in [
        "|",
        "@el |",
        "|@el",
        "me@example|",
        "me@|",
        "https:|",
        "https:/|",
        "https://|",
        "src/review|",
        "and/or|",
        "12:30|",
        "at 12:|",
        ":|",
        ":h|",
        ":)|",
        " :12|",
        "/home/deniz|",
        "(/review|",
        "/rev_|",
        "@el.|",
        "a:he|",
        "@@el|",
        "x_@el|",
    ] {
        assert_eq!(opens(nothing), None, "{nothing}");
    }
}

/// W-1: without oneself, and those whose name begins with it first.
#[test]
fn people_who_begin_with_it_come_first_and_never_oneself() {
    let all = ["can", "zeynep-can", "Elif", "deniz", "canan"].map(person);
    let found = |typed: &str| people(typed, &all, "acc_can").iter().map(|p| p.login.as_str()).collect::<Vec<_>>();
    assert_eq!(found(""), ["canan", "deniz", "Elif", "zeynep-can"]);
    assert_eq!(found("CAN"), ["canan", "zeynep-can"]);
    assert_eq!(found("el"), ["Elif"]);
    assert_eq!(found("x"), [""; 0]);
}

/// AC-2: GitHub's names have letters, digits and dashes, those of a company also `_`.
#[test]
fn whoever_is_picked_is_named_by_the_message() {
    for login in ["elif", "Deniz-K", "x", "can2", "42", "ayse_shop", "a-b-c", "can-"] {
        for text in ["@|", "hi @|", "hi (@|) there", "@| /review", "first\n@|\nlast"] {
            let text = picked(text, |b| b.person(login)).replace('|', "");
            assert!(names(&text, login), "{login}: {text}");
        }
    }
    for (text, login) in
        [("@elif_shop hi", "elif"), ("@elif-k", "elif"), ("@elif2", "elif"), ("me@elif", "elif"), ("@el", "elif")]
    {
        assert!(!names(text, login), "{text} is somebody else");
    }
}

/// W-1, W-3: what is written, and where one goes on.
#[test]
fn a_pick_takes_the_place_of_what_was_typed() {
    let elif = |b: &Begun| b.person("elif");
    assert_eq!(picked("@|", elif), "@elif |");
    assert_eq!(picked("hi @EL|", elif), "hi @elif |");
    assert_eq!(picked("hi @el| there", elif), "hi @elif |there", "one space is enough");
    assert_eq!(picked("hi @el|if there", elif), "hi @elif |there", "the rest of the name is no word of its own");
    assert_eq!(picked("hi @|review this", elif), "hi @elif |review this", "another word stays");
    assert_eq!(picked("@el|\nmore", elif), "@elif |\nmore");
    assert_eq!(picked("ship it :roc|", |b| b.emoji("🚀")), "ship it 🚀|");
}

/// W-2.
#[test]
fn commands_are_found_by_how_they_begin() {
    let command = |name: &str| TeamCommand { name: name.into(), skill: "review.md".into(), to: None };
    let all = ["review", "Prices", "deploy", "pre-review"].map(command);
    let found = |typed: &str| commands(typed, &all).iter().map(|c| c.name.as_str()).collect::<Vec<_>>();
    assert_eq!(found(""), ["deploy", "pre-review", "Prices", "review"]);
    assert_eq!(found("re"), ["review", "pre-review"]);
    assert_eq!(found("x"), [""; 0]);
    for text in ["/|", "look? /re|", "/Rev|iew", "@elif\n/r|", "/| the prices"] {
        let written = picked(text, |b| b.command("review")).replace('|', "");
        assert!(called(&message("acc_elif", &written), "elif", &all).is_some(), "{written}");
    }
    assert_eq!(picked("/Rev|iew it", |b| b.command("review")), "/review |it");
}

/// W-5: a button writes the sign where a list opens, and nothing is lost.
#[test]
fn a_button_writes_its_sign_so_that_the_list_opens() {
    for list in [List::People, List::Commands] {
        for text in ["|", "hi|", "hi |", "hi| there", "he|llo", "me@|", "a\n|b", "ab🎉|"] {
            let (text, cursor) = at_cursor(text);
            let written = with_sign(&text, cursor..cursor, list);
            let open = begun(&written.text, written.cursor).map(|b| (b.list, b.typed().to_owned()));
            assert_eq!(open, Some((list, String::new())), "{}", written.text);
            let kept: String = written.text.replacen(list.sign(), "", 1).split_whitespace().collect();
            let there: String = text.split_whitespace().collect();
            assert!(kept == there || text.contains('@'), "{text}: {}", written.text);
        }
    }
    let over = with_sign("hi you all", 3..6, List::People);
    assert_eq!(shown(&over.text, over.cursor), "hi @| all", "what was selected is replaced, as by typing");
}

/// AC-10: a sign can be several characters: a picture and its selector, a skin tone, a flag.
#[test]
fn the_cursor_never_stands_inside_a_sign() {
    let text = "a❤️👍🏽🇹🇷e\u{301}\nş";
    let mut stops = vec![0];
    while *stops.last().unwrap() < text.len() {
        stops.push(after(text, *stops.last().unwrap()));
    }
    let signs: Vec<&str> = stops.windows(2).map(|w| &text[w[0]..w[1]]).collect();
    assert_eq!(signs, ["a", "❤️", "👍🏽", "🇹🇷", "e\u{301}", "\n", "ş"]);
    let mut back = vec![text.len()];
    while *back.last().unwrap() > 0 {
        back.push(before(text, *back.last().unwrap()));
    }
    back.reverse();
    assert_eq!(back, stops);
    for at in 0..=text.len() + 3 {
        let there = whole(text, at);
        assert!(stops.contains(&there) && there <= at, "{at}: {there}");
    }
    assert_eq!((before("", 0), after("", 0), whole("", 4)), (0, 0, 0));
}

/// W-3, in the language of the app, and in English always.
#[test]
fn emojis_are_found_by_their_names() {
    use weavr_app_model::emojis::find;
    let first = |typed: &str, lang| find(typed, lang).first().map(|e| e.sign);
    assert_eq!(first("rocket", Lang::En), Some("🚀"));
    assert_eq!(first("roket", Lang::Tr), Some("🚀"));
    assert_eq!(first("rocket", Lang::Tr), Some("🚀"));
    assert!(find("tesekkur", Lang::Tr).iter().any(|e| e.sign == "🙏"), "also without Turkish letters");
    assert!(find("love", Lang::Tr).iter().any(|e| e.sign == "❤️"));
    assert!(find("he", Lang::En)[0].name(Lang::En).starts_with("he"), "those that begin with it first");
    assert!(find("qqq", Lang::En).is_empty());
}
