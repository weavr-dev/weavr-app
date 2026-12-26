//! What is offered while somebody writes to the team, and what a pick writes (`conversation-5`,
//! W-1 to W-5).
#![allow(clippy::unwrap_used)]
use weavr_app_model::talk::{MOST_SHOWN, Message, Person, Room, TeamCommand, called, names, shown_names};
use weavr_app_model::text::Lang;
use weavr_app_model::writing::{Begun, List, Shown, after, before, begun, commands, people, shown_in, whole, with_sign};
use weavr_client::{ShownCommands, TalkState};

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

fn command(owner: &str, name: &str) -> Shown {
    Shown { owner: person(owner), name: name.into() }
}

fn room(id: &str, to_all: bool) -> Room {
    Room { id: id.into(), team: "team_1".into(), name: "Shop".into(), to_all, unread: 0 }
}

/// W-2, D-1: also nobody who left the team, though their names stay known for a while.
#[test]
fn commands_are_those_of_whoever_reads_the_room() {
    let of = |login: &str, names: &[&str]| ShownCommands {
        account: format!("acc_{login}"),
        names: names.iter().map(|&n| n.to_owned()).collect(),
    };
    let all =
        [of("deniz", &["deploy", "review"]), of("elif", &["Prices", "review"]), of("zeynep", &["left"]), of("can", &["own"])];
    let people = ["can", "deniz", "elif"].map(person);
    let found = |typed: &str, room: &Room| {
        let shown = shown_in(room, &people, "acc_can", &all);
        commands(typed, &shown).iter().map(|c| format!("{} {}", c.name, c.owner.login)).collect::<Vec<_>>()
    };
    let team = room("team_1", true);
    assert_eq!(found("", &team), ["deploy deniz", "Prices elif", "review deniz", "review elif"]);
    assert_eq!(found("re", &team), ["review deniz", "review elif"]);
    assert_eq!(found("", &room("acc_elif", false)), ["Prices elif", "review elif"]);
    assert_eq!(found("", &room("acc_zeynep", false)), [""; 0]);
}

/// AC-3: also if the message named nobody before; and what the owner's computer makes of it.
#[test]
fn a_command_that_is_picked_calls_it_at_its_owner() {
    let review = command("elif", "review");
    let theirs = [TeamCommand { name: "Review".into(), skill: "review.md".into(), to: None, shown: true }];
    let pick = |text: &str, to_all: bool| picked(text, |b| b.command(&review, to_all));
    assert_eq!(pick("/|", true), "@elif /review |");
    assert_eq!(pick("could you look? /re|", true), "could you look? @elif /review |");
    assert_eq!(pick("@Elif /re|", true), "@Elif /review |", "named already");
    assert_eq!(pick("@deniz /re|", true), "@deniz @elif /review |", "somebody else is");
    assert_eq!(pick("/re|", false), "/review |", "for a reader of two nobody is named");
    assert_eq!(pick("/Rev|iew it", false), "/review |it");
    for text in ["/|", "look? /re|", "@elif /|", "@deniz\n/r|", "/| the prices"] {
        let written = pick(text, true).replace('|', "");
        assert!(called(&message("team_1", &written), "elif", &theirs).is_some(), "{written}");
        let written = pick(text, false).replace('|', "");
        assert!(called(&message("acc_elif", &written), "elif", &theirs).is_some(), "{written}");
    }
}

/// N-1, AC-6, and what the service takes: 50 names, each once whatever its capital letters.
#[test]
fn only_what_is_shown_goes_to_teammates() {
    let old: TeamCommand = serde_json::from_str(r#"{"name": "review", "skill": "review.md"}"#).unwrap();
    assert!(!old.shown, "it was made when nobody saw any");
    let make = |name: &str, shown| TeamCommand { name: name.into(), skill: "review.md".into(), to: None, shown };
    let all = [old, make("Deploy", true), make("deploy", true), make("no name", true), make("prices", true), make("own", false)];
    assert_eq!(shown_names(&all), ["Deploy", "prices"]);
    let many: Vec<TeamCommand> = (0..60).map(|n| make(&format!("c{n:02}"), true)).collect();
    assert_eq!(shown_names(&many).len(), MOST_SHOWN);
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
