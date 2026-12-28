//! Numbers of pull requests and issues in messages (`conversation-7`). All names are made up.
#![allow(clippy::unwrap_used)]
use std::path::Path;

use weavr_app_model::gh::Accounts;
use weavr_app_model::numbers::{
    Kind, MOST, Number, Open, Repository, answer, filter, folder_of_git, login_for, numbers_in, remotes, shortened, some,
};
use weavr_app_model::writing::{List, begun};

fn number(owner: &str, name: &str, number: u64) -> Number {
    Number { repository: Repository::new(owner, name).unwrap(), number }
}

fn open(n: u64, title: &str, at: &str) -> Open {
    Open { number: number("example", "shop", n), kind: Kind::Issue, title: title.into(), author: None, at: at.into() }
}

fn found(text: &str) -> Vec<String> {
    numbers_in(text).into_iter().map(|(_, n)| n.address()).collect()
}

/// AC-1.
#[test]
fn a_number_sign_opens_the_list_only_at_the_beginning_of_a_word() {
    let typed = |text: &str| begun(text, text.len()).filter(|b| b.list == List::Numbers).map(|b| b.typed().to_owned());
    for (text, there) in [("#", ""), ("see #12", "12"), ("(#pri", "pri"), ("#fix-prices", "fix-prices"), ("a\n#ş", "ş")] {
        assert_eq!(typed(text).as_deref(), Some(there), "{text}");
    }
    for none in ["me#1", "a/b#1", "##", "# title", "#12 ", "C#", "x.#1"] {
        assert_eq!(typed(none), None, "{none}");
    }
}

/// N-2.
#[test]
fn digits_and_words_narrow_the_list() {
    let all = [
        open(123, "Fix the prices", "2026-12-04T10:00:00Z"),
        open(12, "Old carts are never emptied", "2026-12-01T10:00:00Z"),
        open(1, "Şimdi 12 kart", "2026-12-02T10:00:00Z"),
        open(212, "Prices in the cart", "2026-12-03T10:00:00Z"),
    ];
    let found = |typed: &str| filter(typed, &all).iter().map(|o| o.number.number).collect::<Vec<_>>();
    assert_eq!(found(""), [123, 212, 1, 12], "the newest first");
    assert_eq!(found("12"), [12, 123], "an equal one first");
    assert_eq!(found("pri"), [123, 212]);
    assert_eq!(found("price-cart"), [212]);
    assert_eq!(found("simdi"), [1]);
    assert_eq!(found("rices"), [0; 0], "only where a word begins");
    assert_eq!(found("-"), [0; 0]);
    let many: Vec<Open> = (1..=200).map(|n| open(n, "x", &format!("{n:04}"))).collect();
    assert_eq!((filter("", &many).len(), filter("", &many)[0].number.number), (MOST, 200));
}

/// AC-2: for every name that GitHub allows, wherever it is picked.
#[test]
fn what_is_picked_is_recognised_by_its_reader() {
    for (owner, name) in [("example", "shop"), ("e", "s"), ("Deniz-K", "shop.web"), ("elif_shop", ".github"), ("42", "a_b-c.")] {
        let picked = number(owner, name, 4_294_967_296);
        for text in ["#", "see #4", "(#sho", "a\n#", "\"#", "🎉#"] {
            let written = begun(text, text.len()).unwrap().number(&picked);
            assert!(written.text.ends_with(&format!("{owner}/{name}#4294967296 ")), "{}", written.text);
            let there: Vec<Number> = numbers_in(&written.text).into_iter().map(|(_, n)| n).collect();
            assert_eq!(there, std::slice::from_ref(&picked), "{}", written.text);
        }
    }
}

/// M-4, M-5, AC-7.
#[test]
fn only_what_github_allows_leads_anywhere_and_only_to_github() {
    let to = |rest: &str| vec![format!("https://github.com/{rest}")];
    assert_eq!(found("example/shop#12"), to("example/shop/issues/12"));
    assert_eq!(found("Look at (Example/shop.web#12), please."), to("Example/shop.web/issues/12"));
    assert_eq!(found("example/shop#12. And more"), to("example/shop/issues/12"));
    assert_eq!(found("a/b#1 c/d#2").len(), 2);
    let long = |n: usize| "a".repeat(n);
    for none in [
        "#12",
        "shop#12",
        "/shop#12",
        "example/#12",
        "example/shop#",
        "example/shop#0",
        "example/shop#012",
        "example/shop#12345678901",
        "example/shop#12a",
        "example/shop#12/files",
        "example/shop#12_",
        "example/shop#12.5",
        "example/shop #12",
        "example/..#1",
        "example/.#1",
        "../shop#1",
        "-x/shop#1",
        "x-/shop#1",
        "more/example/shop#1",
        "https://evil.example/shop#1",
        "https://evil.example/a/b#1",
        "evil.example/shop#1",
        "me@example/shop#1",
        "example\\shop#1",
        "example/shöp#1",
        "example/shop?x#1",
        "example/shop%2e#1",
        &format!("{}/shop#1", long(40)),
        &format!("example/{}#1", long(101)),
    ] {
        assert_eq!(found(none), [""; 0], "{none}");
    }
    assert_eq!(found(&format!("{}/{}#1", long(39), long(100))).len(), 1);
}

/// M-3: what stands around it stays, and each place is that of its number.
#[test]
fn a_reader_sees_it_short() {
    let (text, there) = shortened("🎉 example/shop#12, (elif/cart#7) and a/b");
    assert_eq!(text, "🎉 shop#12, (cart#7) and a/b");
    let places: Vec<&str> = there.iter().map(|(at, _)| &text[at.clone()]).collect();
    assert_eq!(places, ["shop#12", "cart#7"]);
    assert_eq!(there[1].1, number("elif", "cart", 7));
    assert_eq!(shortened("nothing #1"), ("nothing #1".to_owned(), Vec::new()));
}

/// AC-9.
#[test]
fn the_repositories_are_read_from_the_settings_of_git() {
    let settings = r#"
[core]
	url = https://github.com/no/remote.git
[remote "fork"]
	url = git@github.com:elif/shop.git
[remote "upstream"]
	fetch = +refs/heads/*:refs/remotes/upstream/*
	URL = "ssh://git@github.com/example/shop.git"
; url = https://github.com/a/comment
[remote "elsewhere"]
	url = https://git.example.com/example/other.git
[remote "origin"] 
	url = https://can@github.com/can/shop/
	pushurl = https://github.com/not/this
[branch "main"]
	remote = origin
"#;
    let names = |all: &[Repository]| all.iter().map(Repository::name).collect::<Vec<_>>();
    assert_eq!(names(&remotes(settings)), ["can/shop", "example/shop", "elif/shop"]);
    let of = |url: &str| names(&remotes(&format!("[remote \"origin\"]\r\nurl={url}\r\n")));
    for good in [
        "https://github.com/example/shop",
        "https://GitHub.com/example/shop.git",
        "http://github.com/example/shop.git",
        "git@github.com:example/shop.git",
        "github.com:example/shop",
        "ssh://git@ssh.github.com:443/example/shop.git",
        "git://github.com/example/shop.git",
    ] {
        assert_eq!(of(good), ["example/shop"], "{good}");
    }
    for bad in [
        "https://github.com.evil.example/a/b",
        "https://evil.example/github.com/a/b",
        "https://github.com@evil.example/a/b",
        "https://github.com/a",
        "https://github.com/a/b/c",
        "https://github.com/a/..",
        "../shop",
        "C:/code/github.com/shop",
        "",
    ] {
        assert_eq!(of(bad), [""; 0], "{bad}");
    }
}

#[test]
fn a_worktree_says_where_its_settings_are() {
    let there = folder_of_git(Path::new("/work/shop-2"), "gitdir: /work/shop/.git/worktrees/shop-2\n");
    assert_eq!(there.as_deref(), Some(Path::new("/work/shop/.git/worktrees/shop-2")));
    let there = folder_of_git(Path::new("/work/shop"), "gitdir: ../.git/modules/shop");
    assert_eq!(there.as_deref(), Some(Path::new("/work/shop/../.git/modules/shop")));
    assert_eq!(folder_of_git(Path::new("/work"), "something else"), None);
}

/// N-4: each once, and five at most.
#[test]
fn some_repositories_are_asked_for() {
    let all = |names: &[&str]| names.iter().map(|n| Repository::new("example", n).unwrap()).collect::<Vec<_>>();
    let names: Vec<String> = some([all(&["shop", "cart"]), all(&["Shop", "a", "b"]), all(&["c", "d"])].into_iter().flatten())
        .iter()
        .map(Repository::name)
        .collect();
    assert_eq!(names, ["example/shop", "example/cart", "example/a", "example/b", "example/c"]);
}

/// AC-5.
#[test]
fn the_login_is_ones_own_as_gh_writes_it() {
    let accounts =
        |active: Option<&str>| Accounts { logins: vec!["elif".into(), "Can-K".into()], active: active.map(str::to_owned) };
    assert_eq!(login_for(&accounts(Some("elif")), "can-k"), Some("Can-K"));
    assert_eq!(login_for(&accounts(Some("elif")), "deniz"), Some("elif"));
    assert_eq!(login_for(&accounts(None), "deniz"), None);
    assert_eq!(login_for(&Accounts::default(), "deniz"), None);
}

/// AC-8, 3.3: what others wrote is a line of text and nothing else.
#[test]
fn what_github_says_is_data() {
    let title = format!("a\\u202eb\\u0007\\n\\u200b c\\t{}", "x".repeat(10_000));
    let said = format!(
        r#"{{"data":{{"repository":{{"nameWithOwner":"example/shop","pullRequests":{{"nodes":[
            {{"number":7,"title":"{title}","isDraft":true,"createdAt":"2026-12-04T10:00:00Z","author":{{"login":"elif"}}}},
            {{"number":8,"title":"Two","isDraft":false,"createdAt":"2026-12-05T10:00:00Z","author":null}},
            {{"number":0,"title":"No number","isDraft":false,"createdAt":"2026-12-05T10:00:00Z","author":null}},
            {{"number":9,"title":"A bad login","isDraft":false,"createdAt":"2026-12-05T10:00:00Z","author":{{"login":"a b"}}}},
            {{"title":"Nothing else"}}, null]}},
            "issues":{{"nodes":[{{"number":3,"title":" ","createdAt":"2026-12-06T10:00:00Z","author":{{"login":"deniz"}}}}]}}}}}}}}"#
    );
    let all = answer(&said).unwrap().unwrap();
    let seen: Vec<_> = all.iter().map(|o| (o.number.number, o.kind, o.author.as_deref())).collect();
    assert_eq!(seen, [(7, Kind::Draft, Some("elif")), (8, Kind::PullRequest, None), (3, Kind::Issue, Some("deniz"))]);
    let title = &all[0].title;
    assert!(title.starts_with("ab c xxx") && title.ends_with('…'), "{title}");
    assert_eq!(title.chars().count(), 200);
    // One that this login may not see, and what is no answer at all.
    let none = r#"{"data":{"repository":null},"errors":[{"type":"NOT_FOUND","message":"Could not resolve"}]}"#;
    assert_eq!(answer(none), Some(None));
    for none in ["", "no such host", "[]", r#"{"message":"Bad credentials"}"#] {
        assert_eq!(answer(none), None, "{none}");
    }
    // Issues can be turned off, and a name that GitHub would not give leads nowhere.
    let off = r#"{"data":{"repository":{"nameWithOwner":"example/shop","pullRequests":{"nodes":[]},"issues":null}}}"#;
    assert_eq!(answer(off), Some(Some(Vec::new())));
    assert_eq!(answer(&off.replace("example/shop", "example/shop/../x")), Some(None));
}
