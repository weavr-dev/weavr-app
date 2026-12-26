//! A README was written by a stranger and comes over the network: what is not as it should be is not
//! shown, and nothing of it is more than text.
#![allow(clippy::unwrap_used, clippy::panic)]
use serde_json::{Value, json};
use weavr_app_model::gallery;
use weavr_app_model::readme::{BLOCKS, BYTES, Block, CODE, PICTURE, Picture, Readme, SIDE, WORDS, plain, read};
use weavr_app_model::text::Lang;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn file(blocks: Value, pictures: Value) -> Value {
    json!({"format": 1, "entry": {"from": format!("elif/clock@{COMMIT}")}, "pictures": pictures, "readme": {"en": blocks, "tr": null}, "cut": false})
}

fn readme(blocks: Value) -> Option<Readme> {
    read(&file(blocks, json!({})).to_string(), &format!("elif/clock@{COMMIT}"), Lang::En)
}

fn picture(sign: char, width: u32, height: u32) -> Value {
    json!({"large": format!("picture-{}.png", sign.to_string().repeat(64)), "width": width, "height": height})
}

/// A README of pictures alone.
fn pictures(all: Vec<Value>) -> Readme {
    let blocks: Vec<Value> =
        (0..all.len()).map(|n| json!({"t": "picture", "name": format!("p{n}"), "alt": format!("alt {n}")})).collect();
    let all: serde_json::Map<String, Value> = all.into_iter().enumerate().map(|(n, one)| (format!("p{n}"), one)).collect();
    read(&file(blocks.into(), all.into()).to_string(), &format!("elif/clock@{COMMIT}"), Lang::En).unwrap()
}

fn p(words: &str) -> Value {
    json!({"t": "p", "text": [{"s": words}]})
}

fn words(block: &Block) -> String {
    match block {
        Block::Paragraph(text) | Block::Heading(_, text) => plain(text),
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_kind_of_block_is_read_and_an_unknown_one_is_passed_over() {
    let all = readme(json!([
        {"t": "h", "level": 2, "id": "what", "text": [{"s": "What"}]},
        {"t": "p", "text": [{"s": "a "}, {"s": "b", "b": true, "i": true, "later": 1}, {"s": "c", "c": true, "to": "https://weavr.dev/x"}]},
        {"t": "video", "text": "x"}, 7, {"t": "p", "text": "x"}, {"t": "p", "text": []},
        {"t": "list", "start": 3, "items": [[p("one"), {"t": "list", "items": [[p("two")]]}]]},
        {"t": "quote", "blocks": [p("said")]},
        {"t": "rule"},
        {"t": "code", "code": "let a;\n\tb", "lang": "js"},
        {"t": "table", "head": [[{"s": "h"}]], "rows": [[[{"s": "k"}]]]}
    ]))
    .unwrap();
    assert_eq!(all.blocks.len(), 7, "{all:?}");
    let Block::Paragraph(text) = &all.blocks[1] else { panic!() };
    assert!(text[1].bold && text[1].italic && text[2].code && !text[0].bold);
    assert_eq!(text[2].to.as_deref(), Some("https://weavr.dev/x"));
    let Block::List(Some(3), items) = &all.blocks[2] else { panic!("{:?}", all.blocks[2]) };
    assert!(matches!(&items[0][1], Block::List(None, inside) if words(&inside[0][0]) == "two"));
    assert!(matches!(&all.blocks[5], Block::Code(code) if code == "let a;\n    b"));
    assert!(matches!(&all.blocks[6], Block::Table(head, rows) if plain(&head[0]) == "h" && plain(&rows[0][0]) == "k"));
}

/// The file is of the commit that would be installed, or it is not shown.
#[test]
fn a_file_of_another_commit_or_format_is_none() {
    let good = file(json!([p("x")]), json!({}));
    let of = |file: &Value, from: &str| read(&file.to_string(), from, Lang::En).is_some();
    assert!(of(&good, &format!("elif/clock@{COMMIT}")) && of(&good, &format!("Elif/Clock@{COMMIT}")));
    assert!(!of(&good, &format!("elif/clock@{}", "a".repeat(40))) && !of(&good, &format!("can/clock@{COMMIT}")));
    for (field, value) in
        [("format", json!(2)), ("format", Value::Null), ("entry", json!({})), ("readme", json!({"en": []})), ("readme", json!(7))]
    {
        let mut other = good.clone();
        other[field] = value;
        assert!(!of(&other, &format!("elif/clock@{COMMIT}")), "{field}");
    }
    assert!(!of(&json!({"format": 1}), "") && read("<html>", "", Lang::En).is_none());
}

#[test]
fn turkish_is_read_where_there_is_some() {
    let mut both = file(json!([p("Hello")]), json!({}));
    let get = |file: &Value, lang| words(&read(&file.to_string(), &format!("elif/clock@{COMMIT}"), lang).unwrap().blocks[0]);
    assert_eq!(get(&both, Lang::Tr), "Hello");
    both["readme"]["tr"] = json!([p("Merhaba")]);
    assert_eq!((get(&both, Lang::Tr), get(&both, Lang::En)), ("Merhaba".into(), "Hello".into()));
}

#[test]
fn no_sign_turns_hides_or_covers_anything() {
    let trick = "a\u{202e}b\u{200b}c\u{2066}d\u{7}e\nf\tZ\u{351}\u{352}\u{353}\u{354}\u{355}";
    let seen = "abcde f Z\u{351}\u{352}\u{353}";
    let all = readme(json!([p(trick), {"t": "code", "code": trick}, {"t": "picture", "name": "p1", "alt": trick},
        {"t": "table", "head": [[{"s": trick}]], "rows": []}, p("\u{202e}\u{200b}")]))
    .unwrap();
    assert_eq!((words(&all.blocks[0]).as_str(), words(&all.blocks[2]).as_str()), (seen, seen));
    assert!(matches!(&all.blocks[1], Block::Code(code) if code == "abcde\nf    Z\u{351}\u{352}\u{353}"), "{:?}", all.blocks[1]);
    assert!(matches!(&all.blocks[3], Block::Table(head, _) if plain(&head[0]) == seen));
    assert_eq!(all.blocks.len(), 4, "what nobody can see is nothing");
    // Nor by a sum of parts that are good by themselves.
    let marks = json!({"s": "\u{351}\u{352}\u{353}", "b": true});
    let all = readme(json!([{"t": "p", "text": [{"s": "Z"}, marks, marks, {"s": "\u{351}a"}]}])).unwrap();
    assert_eq!(words(&all.blocks[0]), "Za");
}

/// What cannot be shown whole, or would open something else than a page, is plain words.
#[test]
fn a_link_leads_to_a_page_that_can_be_read_or_nowhere() {
    let to = |to: &str| {
        let all = readme(json!([{"t": "p", "text": [{"s": "x", "to": to}]}])).unwrap();
        let Block::Paragraph(text) = &all.blocks[0] else { panic!() };
        text[0].to.clone()
    };
    for good in
        ["https://weavr.dev", "https://example.com/a-b_c/~d?e=f&g=%20#h", "https://github.com/elif/clock/blob/main/a(b).md"]
    {
        assert_eq!(to(good).as_deref(), Some(good));
    }
    let long = format!("https://example.com/{}", "a".repeat(300));
    for bad in [
        "http://example.com",
        "HTTPS://example.com",
        "javascript:alert(1)",
        "file:///C:/x.exe",
        "ms-settings:",
        "//example.com",
        "/a",
        "",
        "https://",
        "https:///a",
        "https://weavr.dev@example.com/",
        "https://a b",
        "https://exаmple.com",
        "https://example.com/\u{202e}x",
        "https://example.com/\"x",
        "https://example.com\\@weavr.dev",
        "https://nearby/x",
        "https://example.com:8443/x",
        "https://127.0.0.1/x",
        &long,
    ] {
        assert_eq!(to(bad), None, "{bad}");
    }
}

/// Only our own copies: a name of one, and never an address.
#[test]
fn a_picture_is_one_of_ours_or_its_words() {
    let good = pictures(vec![picture('a', 1440, 900)]);
    assert_eq!(good.pictures, [Picture { file: format!("picture-{}.png", "a".repeat(64)), width: 1440, height: 900 }]);
    assert!(matches!(&good.blocks[0], Block::Picture(0, alt) if alt == "alt 0"));
    let name = "a".repeat(64);
    for file in [
        format!("https://example.com/picture-{name}.png"),
        format!("//example.com/picture-{name}.png"),
        format!("../picture-{name}.png"),
        format!("picture-{name}.svg"),
        format!("picture-{}.png", "A".repeat(64)),
        format!("picture-{}.png", "a".repeat(63)),
        format!("%2e%2e/{name}.png"),
        format!("picture-{name}.png?x"),
        format!("picture-{name}.png\n"),
        String::new(),
    ] {
        let one = pictures(vec![json!({"large": file, "width": 9, "height": 9})]);
        assert!(one.pictures.is_empty() && words(&one.blocks[0]) == "alt 0", "{file}");
    }
    for (width, height) in [(0, 9), (9, 0), (SIDE + 1, 9), (9, SIDE + 1)] {
        assert!(pictures(vec![picture('a', width, height)]).pictures.is_empty(), "{width} × {height}");
    }
    assert!(pictures(vec![json!({"large": format!("picture-{name}.png"), "width": -9, "height": 9})]).pictures.is_empty());
}

#[test]
fn there_are_so_many_pictures_and_pixels_and_no_more() {
    let sign = |n: usize| char::from_digit(n as u32, 16).unwrap();
    let many = pictures((0..16).map(|n| picture(sign(n), 100, 100)).collect());
    assert_eq!((many.pictures.len(), many.blocks.len()), (12, 16));
    assert_eq!(words(&many.blocks[12]), "alt 12");
    let large = pictures((0..4).map(|n| picture(sign(n), SIDE, SIDE)).collect());
    assert_eq!(large.pictures.len(), 2, "the app holds them all at once");
    // The same one twice is one.
    let twice = readme_of_one_picture_twice();
    assert!(twice.pictures.len() == 1 && matches!(twice.blocks[1], Block::Picture(0, _)));
}

fn readme_of_one_picture_twice() -> Readme {
    let one = json!({"t": "picture", "name": "p1", "alt": ""});
    let all = file(json!([one, one]), json!({"p1": picture('a', 9, 9)}));
    read(&all.to_string(), &format!("elif/clock@{COMMIT}"), Lang::En).unwrap()
}

/// What is too much ends it there, and that is said.
#[test]
fn a_readme_without_an_end_is_cut() {
    let nested = |deep: usize| (0..deep).fold(p("x"), |inside, _| json!({"t": "quote", "blocks": [inside]}));
    let row = |cells: usize| vec![json!([{"s": "c"}]); cells];
    let table = |cells: usize, rows: usize| json!({"t": "table", "head": row(cells), "rows": vec![row(cells); rows]});
    for (good, bad) in [
        (nested(3), nested(4)),
        (nested(3), nested(30)),
        (json!({"t": "code", "code": "a".repeat(CODE)}), json!({"t": "code", "code": "a".repeat(CODE + 1)})),
        (p(&"a".repeat(WORDS)), p(&"a".repeat(WORDS + 1))),
        (table(12, 100), table(13, 1)),
        (table(1, 1), table(1, 101)),
        (json!({"t": "quote", "blocks": vec![table(12, 60); 3]}), json!({"t": "quote", "blocks": vec![table(12, 99); 3]})),
        (json!({"t": "list", "items": vec![vec![p("x")]; 300]}), json!({"t": "list", "items": vec![vec![p("x")]; BLOCKS]})),
    ] {
        let kept = readme(json!([p("a"), good, p("b")])).unwrap();
        assert_eq!((kept.blocks.len(), kept.cut), (3, false));
        let kept = readme(json!([p("a"), bad, p("b")])).unwrap();
        assert_eq!((kept.blocks.len(), kept.cut), (1, true), "{:.80}", bad.to_string());
    }
    let many = readme(vec![p("x"); BLOCKS + 1].into()).unwrap();
    assert_eq!((many.blocks.len(), many.cut), (BLOCKS, true));
    let links = json!({"t": "p", "text": vec![json!({"s": "x", "to": "https://example.com"}); 300]});
    let Block::Paragraph(text) = &readme(json!([links])).unwrap().blocks[0] else { panic!() };
    assert_eq!(text.iter().filter(|part| part.to.is_some()).count(), 200, "each is a stop for the keyboard");
    // The site makes none that is larger.
    let mut large = file(json!([p("x")]), json!({}));
    let of = |file: &Value| read(&file.to_string(), &format!("elif/clock@{COMMIT}"), Lang::En).is_some();
    assert!(of(&large));
    large["later"] = "x".repeat(BYTES).into();
    assert!(!of(&large));
    let mut cut = file(json!([p("x")]), json!({}));
    cut["cut"] = true.into();
    assert!(read(&cut.to_string(), &format!("elif/clock@{COMMIT}"), Lang::En).unwrap().cut);
}

/// First its beginning, and as far as its first picture if that comes soon.
#[test]
fn the_first_part_has_the_first_picture_and_does_not_end_with_a_heading() {
    let long = p(&"a".repeat(500));
    let heading = json!({"t": "h", "level": 2, "text": [{"s": "More"}]});
    let shot = json!({"t": "picture", "name": "p1", "alt": ""});
    let first = |blocks: Vec<Value>| {
        let all = file(blocks.into(), json!({"p1": picture('a', 9, 9)}));
        read(&all.to_string(), &format!("elif/clock@{COMMIT}"), Lang::En).unwrap().first()
    };
    let (l, h, s) = (|| long.clone(), || heading.clone(), || shot.clone());
    assert_eq!(first(vec![p("a"), p("b")]), 2, "all of a short one");
    assert_eq!(first(vec![l(), l(), l(), l(), l()]), 3);
    assert_eq!(first(vec![l(), l(), h(), l(), l(), s(), l(), l()]), 6);
    assert_eq!(first(vec![s(), l(), l(), h(), l(), l()]), 5, "a picture first, and words with it");
    assert_eq!(first(vec![l(), l(), l(), h(), l(), l(), l(), l(), s(), l()]), 3, "one that comes late waits");
    assert_eq!(first(vec![p(&"a".repeat(1100)), h(), h(), p(&"a".repeat(200)), l()]), 4);
    assert_eq!(first(vec![p(&"a".repeat(1198)), h(), l(), l()]), 1);
    // What is left out would be less than the button that shows it.
    assert_eq!(first(vec![l(), l(), l(), p("The end.")]), 4);
}

// ---- the picture itself ----

fn part(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let long = (body.len() as u32).to_be_bytes();
    [&long[..], kind, body, &[0; 4]].concat()
}

fn png(width: u32, height: u32, more: &[Vec<u8>]) -> Vec<u8> {
    let head = [&width.to_be_bytes()[..], &height.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    [b"\x89PNG\r\n\x1a\n".to_vec(), part(b"IHDR", &head), more.concat(), part(b"IDAT", b"x"), part(b"IEND", b"")].concat()
}

#[test]
fn a_file_is_only_decoded_if_it_is_a_png_of_the_size_that_was_said() {
    let said = Picture { file: String::new(), width: 40, height: 30 };
    assert!(said.is(&png(40, 30, &[part(b"PLTE", &[0; 6]), part(b"tRNS", &[0])])));
    let good = png(40, 30, &[]);
    let large = |long: usize| png(40, 30, &[part(b"IDAT", &vec![0; long])]);
    assert!(said.is(&large(PICTURE - 200)) && !said.is(&large(PICTURE)));
    let mut beyond = good.clone();
    beyond[33..37].copy_from_slice(&u32::MAX.to_be_bytes());
    for wrong in [
        png(41, 30, &[]),
        png(40, 60_000, &[]),
        png(40, 30, &[part(b"iCCP", b"x")]),
        png(40, 30, &[part(b"IHDR", &[0; 13])]),
        b"<svg/>".to_vec(),
        Vec::new(),
        good[..20].to_vec(),
        good[..good.len() - 12].to_vec(),
        [good.clone(), b"more".to_vec()].concat(),
        beyond,
        [vec![0xff, 0xd8, 0xff], good[3..].to_vec()].concat(),
    ] {
        assert!(!said.is(&wrong), "{:?}", &wrong[..wrong.len().min(60)]);
    }
}

// ---- where it is ----

#[test]
fn the_name_of_its_file_comes_from_the_entry() {
    let of = |from: &str| {
        let list = json!({"format": 1, "entries": [{"kind": "mod", "name": "x", "from": from}]});
        gallery::read(&list.to_string()).unwrap()[0].readme()
    };
    assert_eq!(of(&format!("Elif/My.Clock@{COMMIT}")).as_deref(), Some("mods/elif/my.clock/readme.json"));
    // Without a commit nobody knows what would be installed; and it stands at the root of a repository.
    for from in ["elif/clock", "elif/clock@main", &format!("elif/clock/folder@{COMMIT}")] {
        assert_eq!(of(from), None, "{from}");
    }
}
