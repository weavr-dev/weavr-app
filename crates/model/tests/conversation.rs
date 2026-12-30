//! How a conversation is read at a glance (`conversation-5`, L-1 to L-3).
#![allow(clippy::unwrap_used)]
use weavr_app_model::conversation::{Day, Line, Mark, day, is_large, letter, lines, marks};
use weavr_app_model::sealed;
use weavr_app_model::talk::Message;
use weavr_app_model::theme::{DARK, LIGHT, PICKED, Theme, contrast};
use weavr_client::{LineCase, TalkLine, TalkState};

const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

fn wrote(login: &str, at_ms: i64) -> Message {
    Message {
        id: format!("{login}{at_ms}"),
        sent_id: format!("{login}{at_ms}"),
        account: None,
        team: "team_1".into(),
        room: "team_1".into(),
        login: login.into(),
        mine: login == "can",
        text: "hi".into(),
        at_ms,
        unread: false,
        state: TalkState::Sent,
        waits_for: Vec::new(),
        written_on: None,
        not_locked: false,
        may_run: None,
        left: Vec::new(),
        sign: None,
    }
}

/// `-` for a day, a name for a head, `.` for what stands below one.
fn seen(messages: &[Message], local: impl Fn(i64) -> i64) -> String {
    seen_with(messages, &[], local)
}

/// The same with news, each `!`.
fn seen_with(messages: &[Message], news: &[i64], local: impl Fn(i64) -> i64) -> String {
    let all: Vec<&Message> = messages.iter().collect();
    let line = |at_ms: &i64| TalkLine {
        case: LineCase::NewPerson,
        at_ms: *at_ms,
        room: None,
        account: None,
        login: None,
        device: None,
        computer: None,
        other: None,
    };
    let news = sealed::lines(&news.iter().map(line).collect::<Vec<_>>());
    let one = |line: Line| match line {
        Line::Day(_) => "-".to_owned(),
        Line::Message { of, head: true } => of.login.clone(),
        Line::Message { .. } => ".".to_owned(),
        Line::News(_) => "!".to_owned(),
    };
    lines(&all, &news.iter().collect::<Vec<_>>(), local).into_iter().map(one).collect::<Vec<_>>().join(" ")
}

/// L-1, just before five minutes, at them and after.
#[test]
fn what_one_person_writes_within_five_minutes_has_one_head() {
    let at = |login: &str, ms: i64| wrote(login, 10 * DAY + ms);
    let all = [at("elif", 0), at("elif", MINUTE), at("elif", 5 * MINUTE - 1), at("elif", 5 * MINUTE)];
    assert_eq!(seen(&all, |ms| ms), "- elif . . elif", "counted from the head, whose time is read for all of them");
    let all = [at("elif", 0), at("deniz", 1), at("elif", 2), at("can", 3), at("can", 4)];
    assert_eq!(seen(&all, |ms| ms), "- elif deniz elif can .");
    // A clock that is behind.
    assert_eq!(seen(&[at("elif", 6 * MINUTE), at("elif", 0)], |ms| ms), "- elif elif");
}

/// `conversation-10`: news stands at its time, on its day, and what follows it says anew who wrote.
#[test]
fn news_stands_at_its_time_among_the_messages() {
    let all = [wrote("elif", 10 * DAY), wrote("elif", 10 * DAY + 2)];
    assert_eq!(seen_with(&all, &[10 * DAY + 1], |ms| ms), "- elif ! elif");
    assert_eq!(seen_with(&all, &[10 * DAY - 1, 11 * DAY], |ms| ms), "- ! - elif . - !");
    assert_eq!(seen_with(&[], &[5], |ms| ms), "- !");
}

#[test]
fn a_line_names_each_new_day() {
    let night = 11 * DAY;
    let all = [wrote("elif", night - 2), wrote("elif", night - 1), wrote("elif", night), wrote("elif", night + 1)];
    assert_eq!(seen(&all, |ms| ms), "- elif . - elif .", "a head begins again on a new day");
    // Three hours further east it was the same day all along.
    assert_eq!(seen(&all, |ms| ms + 3 * 60 * MINUTE), "- elif . . .");
    assert_eq!(seen(&[], |ms| ms), "");
}

#[test]
fn days_are_named_as_people_name_them() {
    let of = |text: &str| weavr_app_model::time::from_iso(text).unwrap().div_euclid(DAY);
    let today = of("2026-03-01T00:00:00Z");
    assert_eq!(day(today, today), Day::Today);
    assert_eq!(day(of("2026-02-28T23:59:59Z"), today), Day::Yesterday);
    assert_eq!(day(of("2026-02-27T10:00:00Z"), today), Day::On { day: 27, month: 2, year: None });
    assert_eq!(day(of("2024-02-29T10:00:00Z"), today), Day::On { day: 29, month: 2, year: Some(2024) });
    assert_eq!(day(of("2025-12-31T10:00:00Z"), today), Day::On { day: 31, month: 12, year: Some(2025) });
    assert_eq!(day(today + 1, today), Day::On { day: 2, month: 3, year: None }, "a clock that is ahead");
}

/// L-2.
#[test]
fn names_and_commands_are_set_off() {
    let known = ["elif", "deniz", "deniz-k", "can"];
    let commands = ["review", "Deploy"];
    let seen = |text: &str| {
        let all = marks(text, &["Can", "can-before"], None, &known, &commands);
        all.into_iter().map(|(at, mark)| format!("{mark:?} {}", &text[at])).collect::<Vec<_>>()
    };
    assert_eq!(seen("@elif and @CAN: /review, please"), ["Person @elif", "Me @CAN", "Command /review"]);
    assert_eq!(seen("(@deniz-k) @deniz. /deploy!"), ["Person @deniz-k", "Person @deniz", "Command /deploy"]);
    assert_eq!(seen("me@elif @nobody @elifx src/review /reviews /etc https://x.example/review"), [""; 0]);
    assert_eq!(seen("🎉@elif\n/review"), ["Person @elif", "Command /review"]);
    assert_eq!(marks("@ / ", &[""], None, &known, &commands), []);
    assert_eq!(seen("@Can-Before @can-before2"), ["Me @Can-Before"], "another login of this person");
    assert_eq!(seen("@all"), [""; 0]);
    for mark in [Mark::Me, Mark::Person] {
        assert_eq!(marks("(@All) @all-in", &["Can"], Some(mark), &known, &commands), [(1..5, mark)]);
    }
}

/// L-3, with those of others too, which are not offered here.
#[test]
fn up_to_three_emojis_alone_are_drawn_larger() {
    for large in ["🎉", "🎉🎉", " 🎉 ❤️ 👍🏽 ", "🫠", "🇹🇷", "✅", "❤", "☕\n"] {
        assert!(is_large(large), "{large}");
    }
    for usual in ["", " ", "🎉🎉🎉🎉", "ok 🎉", "1", "12", "#", "©", "→", "…", ":)", "a"] {
        assert!(!is_large(usual), "{usual}");
    }
}

#[test]
fn a_person_has_the_same_circle_everywhere() {
    assert_eq!(
        (letter("elif").as_str(), letter("ömer").as_str(), letter("7up").as_str(), letter("").as_str()),
        ("E", "Ö", "7", "?")
    );
    for theme in [&DARK, &LIGHT] {
        assert_eq!(theme.circle("elif"), theme.circle("Elif"), "capital letters are the same name");
        let all: std::collections::BTreeSet<_> =
            ["elif", "deniz", "can", "zeynep", "omer", "ayse", "mert", "selin", "kerem", "ece"].map(|n| theme.circle(n)).into();
        assert!(all.len() >= 4, "they differ: {all:?}");
    }
}

/// Whatever colours somebody gives a design: the letter can be read, and it is not for `unreadable`
/// to say so, since no colour of a file would mend it.
#[test]
fn the_letter_in_a_circle_can_be_read() {
    let odd = Theme { ansi: [0x777777; 16], ..DARK };
    let grey = Theme { ansi: [0x808080; 16], raised: 0x707070, ..LIGHT };
    for theme in [&DARK, &LIGHT, &odd, &grey] {
        for name in ["elif", "deniz", "can", "zeynep", "omer", "ayse", "mert", "selin", "kerem", "ece"] {
            let (ground, letter) = theme.circle(name);
            let c = contrast(letter, ground);
            assert!(c >= 4.5, "{} {name}: {letter:06X} on {ground:06X} is {c:.2}", theme.name);
        }
    }
}

/// L-2: what is set off can be read where it stands, also in a message that is new or chosen.
#[test]
fn what_is_set_off_can_be_read() {
    for t in [&DARK, &LIGHT] {
        let (message, name) = t.called();
        for (what, on) in [
            (t.text, message),
            (t.text, name),
            (t.muted, message),
            (t.accent, message),
            (t.accent, t.raised),
            (t.accent, t.select),
        ] {
            let c = contrast(what, on);
            assert!(c >= 4.5, "{}: {what:06X} on {on:06X} is {c:.2}", t.name);
        }
        assert!(contrast(name, message) > 1.1 && contrast(message, t.raised) > 1.03, "{}: they differ", t.name);
    }
}

/// Our colours and those of the gallery.
fn themes() -> Vec<(String, Theme)> {
    let mut all = vec![("dark".to_owned(), DARK), ("light".to_owned(), LIGHT)];
    let designs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gallery/designs");
    for design in std::fs::read_dir(designs).unwrap() {
        let text = std::fs::read(design.unwrap().path().join("design.json")).unwrap();
        let design: serde_json::Value = serde_json::from_slice(&text).unwrap();
        for (look, own) in [("dark", DARK), ("light", LIGHT)] {
            let Some(colours) = design["colours"][look].as_object() else { continue };
            let mut theme = own;
            for (name, colour) in colours {
                if let (Some(place), Some(hex)) = (theme.colour_mut(name), colour.as_str()) {
                    *place = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap();
                }
            }
            all.push((format!("{} {look}", design["id"]), theme));
        }
    }
    assert!(all.len() > 4, "the gallery has colours");
    all
}

/// Text that is chosen can be read on every ground that a message has, and is seen to be chosen.
#[test]
fn text_that_is_chosen_can_be_read() {
    for (name, t) in &themes() {
        for ground in [t.raised, t.base, t.select, t.called().0, t.own_message()] {
            let part = |shift: u32| {
                let (a, b) = (f64::from((ground >> shift) & 0xFF), f64::from((t.accent >> shift) & 0xFF));
                ((a + (b - a) * f64::from(PICKED)).round() as u32) << shift
            };
            let behind = part(16) | part(8) | part(0);
            let c = contrast(t.text, behind);
            assert!(c >= 4.5, "{name}: text on {behind:06X} is {c:.2}");
            assert!(contrast(behind, ground) >= 1.2, "{name}: {behind:06X} on {ground:06X}");
        }
    }
}

/// The ground of one's own messages: all that stands on it can be read, and it is seen beside the panel,
/// in our colours, in those of the gallery and in odd ones.
#[test]
fn ones_own_messages_can_be_read_and_told_apart() {
    for (name, t) in &themes() {
        let ground = t.own_message();
        for (what, colour) in [("text", t.text), ("muted", t.muted), ("accent", t.accent), ("warning", t.warning)] {
            let c = contrast(colour, ground);
            assert!(c >= 4.5, "{name}: {what} on {ground:06X} is {c:.2}");
        }
        for (what, behind) in [("raised", t.raised), ("base", t.base)] {
            let c = contrast(ground, behind);
            assert!(c >= 1.1, "{name}: {ground:06X} on {what} is {c:.2}");
        }
    }
    // Where nearly nothing can be read, that is no worse than what the design has.
    let faint = Theme { muted: 0x4F6B68, ..DARK };
    let least = contrast(faint.muted, faint.raised).min(contrast(faint.muted, faint.select));
    assert!(contrast(faint.muted, faint.own_message()) >= least);
}
