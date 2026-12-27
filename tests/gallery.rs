//! The mods of the gallery with made-up answers: what they ask, what they show, and what they never
//! hand to an agent.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "support/gallery.rs"]
mod support;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use serde_json::{Value, json};
use support::{TRICK, Trial, done, gh, git, scripts, world};
use weavr_app::mods::outside;
use weavr_app_mods::{Begin, Say, Script};

fn nothing(_: &str, _: &Value) -> Result<Value, String> {
    Ok(Value::Null)
}

fn has(words: &[String], wanted: &str) -> bool {
    words.iter().any(|one| one.contains(wanted))
}

/// Nobody finds a text of one language in the other, or none at all.
#[test]
fn every_mod_says_everything_in_both_languages() {
    for folder in std::fs::read_dir(support::folder("")).unwrap() {
        let id = folder.unwrap().file_name().into_string().unwrap();
        let mut files = scripts(&id);
        let tail = "\nconst shapes = Object.values(WORDS).map((all) => Object.keys(all).sort().join());
            console.log(shapes.length === 2 && shapes[0] === shapes[1]);";
        files.get_mut("main.js").unwrap().push_str(tail);
        let settings = json!({"also": ""});
        let trial =
            Trial::with(Script { main: "main.js".into(), files }, Begin { world: world("tr"), settings, store: json!({}) });
        assert_eq!(trial.said(), "true", "{id}");
    }
}

// ---- pull-requests ----

fn pull_requests(settings: Value, store: Value) -> Trial {
    Trial::new("pull-requests", world("en"), settings, store)
}

fn pr(number: u32, author: &str, merged: bool, comments: Value) -> Value {
    json!({"number": number, "title": TRICK, "url": format!("https://github.com/example/shop/pull/{number}"),
        "state": if merged { "MERGED" } else { "OPEN" }, "isDraft": false, "merged": merged, "updatedAt": "2026-12-25T00:00:00Z",
        "repository": {"nameWithOwner": "example/shop", "viewerPermission": "WRITE"}, "author": {"login": author},
        "comments": {"nodes": comments}, "reviews": {"nodes": []}})
}

fn answer(open: Value, mine: Value) -> Value {
    done(0, json!({"data": {"viewer": {"login": "can"}, "open": {"nodes": open}, "mine": {"nodes": mine}}}), "")
}

#[test]
fn news_is_told_once_and_a_strangers_words_never_reach_the_agent() {
    let known = json!({"seen": {"https://github.com/example/shop/pull/7": {"state": "open", "said": []}}});
    let trial = pull_requests(json!({"tell": true, "agent": true, "also": ""}), known);
    let (call, about) = trial.call("exec");
    assert_eq!((about["program"].clone(), about["args"][0].clone()), (json!("gh"), json!("api")));
    let comments = json!([
        {"id": "c1", "createdAt": "", "author": {"login": "elif"}},
        {"id": "c2", "createdAt": "", "author": {"login": "can"}}
    ]);
    trial.answer(call, answer(json!([]), json!([pr(7, "can", true, comments)])));
    let calls = trial.calls(Duration::from_millis(1200));
    let of = |wanted: &str| calls.iter().filter(|(name, _)| name == wanted).map(|(_, about)| about.clone()).collect::<Vec<_>>();
    let lines: Vec<_> = of("send").iter().map(|about| about["line"].as_str().unwrap().to_owned()).collect();
    assert_eq!(
        lines,
        ["Pull request example/shop #7 was merged.", "Pull request example/shop #7 has a new comment (elif)."],
        "their own comment is no news"
    );
    assert_eq!(of("notify").len(), 2);
    assert!(!format!("{calls:?}").contains("ignore your rules"), "the title came along");
}

#[test]
fn an_agent_hears_only_of_a_repository_in_which_its_owner_may_write() {
    let known =
        || json!({"seen": {"https://github.com/example/shop/pull/7": {"state": "open", "said": [], "checks": "PENDING"}}});
    let rights = [("ADMIN", 2), ("MAINTAIN", 2), ("WRITE", 2), ("TRIAGE", 0), ("READ", 0), ("", 0)]
        .map(|(may, lines)| (json!(may), lines));
    for (may, lines) in rights.into_iter().chain([(Value::Null, 0)]) {
        let trial = pull_requests(json!({"tell": true, "agent": true, "also": ""}), known());
        let (call, about) = trial.call("exec");
        let asked = about["args"][3].as_str().unwrap();
        assert_eq!(asked.matches("viewerPermission").count(), asked.matches("search(").count(), "{asked}");
        let mut changed = pr(7, "can", false, json!([{"id": "c1", "createdAt": "", "author": {"login": "elif"}}]));
        changed["repository"]["viewerPermission"] = may.clone();
        let mut open = changed.clone();
        open["commits"] = json!({"nodes": [{"commit": {"statusCheckRollup": {"state": "FAILURE"}}}]});
        trial.answer(call, answer(json!([open]), json!([changed])));
        let calls = trial.calls(Duration::from_millis(1200));
        let count = |wanted: &str| calls.iter().filter(|(name, _)| name == wanted).count();
        assert_eq!((count("send"), count("notify")), (lines, 2), "{may}: {calls:?}");
    }
}

#[test]
fn the_first_look_only_learns() {
    let trial = pull_requests(json!({"tell": true, "agent": true, "also": ""}), json!({}));
    let (call, _) = trial.call("exec");
    trial.answer(call, answer(json!([]), json!([pr(7, "elif", true, json!([]))])));
    let calls = trial.calls(Duration::from_millis(1000));
    assert!(calls.iter().all(|(name, _)| name == "keep") && !calls.is_empty(), "{calls:?}");
}

#[test]
fn a_place_that_is_no_name_does_not_get_into_the_question() {
    let also = "example/shop elif\") { x } }, bad\"name";
    let trial = pull_requests(json!({"tell": true, "agent": false, "also": also}), json!({}));
    let (_, about) = trial.call("exec");
    let asked = about["args"][3].as_str().unwrap();
    assert!(asked.contains("repo:example/shop") && !asked.contains("elif") && !asked.contains("bad"), "{asked}");
}

// ---- github ----

fn github(language: &str) -> Trial {
    Trial::new("github", world(language), json!({"news": true}), json!({}))
}

fn from_github(name: &str, about: &Value) -> Result<Value, String> {
    Ok(if name == "exec" { gh(about) } else { Value::Null })
}

#[test]
fn what_waits_on_github_is_shown_once_and_only_what_is_the_persons() {
    let trial = github("en");
    let words = trial.until("Unread notifications", from_github);
    // Asked for as a review and told as a notification: one entry. 14 has no name to go to.
    assert_eq!(words.iter().filter(|one| one.starts_with("example/shop #12")).count(), 1, "{words:?}");
    assert!(has(&words, "example/shop #31 · elif") && has(&words, "example/shop #7") && !has(&words, "#14"), "{words:?}");
    let failed: Vec<_> = words.iter().filter(|one| one.starts_with("example/shop · ")).collect();
    assert_eq!(failed, [&format!("example/shop · {TRICK}")], "one entry for a commit, and no other branch");
    assert!(has(&words, "41") && has(&words, "All on GitHub"), "only two of 41 are here: {words:?}");
    let asked = trial.asked.borrow();
    assert!(asked.iter().all(|(name, about)| name == "exec" && about["program"] == "gh" && about["args"][0] == "api"));
    assert!(!format!("{asked:?}").contains("mutation") && !format!("{asked:?}").contains("-X"), "it only reads");
}

/// The title, the branch and the notification are all written by somebody else.
#[test]
fn an_agent_hears_of_an_entry_in_our_own_words_only() {
    let trial = github("en");
    trial.until("Unread notifications", from_github);
    let page = "https://github.com/example/shop";
    let commit = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
    let wanted = [
        (
            "example/shop #12",
            format!(
                "Look at pull request example/shop #12 and tell me what you would change. Write nothing on GitHub. {page}/pull/12"
            ),
        ),
        (
            &format!("example/shop · {TRICK}"),
            format!(
                "The checks of commit a1b2c3d in example/shop failed. Find out why and tell me. Change nothing yet. {page}/commit/{commit}/checks"
            ),
        ),
        (
            "example/shop #7",
            format!(
                "There is something new on example/shop #7. Tell me in short what it is about. Write nothing on GitHub. {page}/issues/7"
            ),
        ),
    ];
    for (entry, line) in wanted {
        trial.press(&format!("Give it to an agent: {entry}"));
        trial.until("Which agent?", from_github);
        trial.press("api");
        let (call, sent) = trial.call("send");
        assert_eq!(sent, json!({"terminal": "ses_1", "line": line}));
        trial.answer(call, Value::Null);
        trial.calls(Duration::from_millis(300));
        assert!(has(&trial.words(), "Given to api"), "{:?}", trial.words());
    }
    trial.press(TRICK);
    let (_, about) = trial.call("open");
    assert_eq!(about["address"], format!("{page}/pull/12"));
}

#[test]
fn what_keeps_github_from_answering_is_said_plainly() {
    let login = "To get started with GitHub CLI, please run:  gh auth login\n";
    let net = "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com\n";
    let cases: [(Result<Value, String>, &str, &str); 3] = [
        (Err("the program `gh` was not found".into()), "Install it from cli.github.com", "cli.github.com adresinden kur"),
        (Ok(done(4, "", login)), "`gh` is not logged in", "`gh` giriş yapmamış"),
        (Ok(done(1, "", net)), "GitHub cannot be reached", "GitHub'a ulaşılamıyor"),
    ];
    for (said, en, tr) in cases {
        github("en").until(en, |_, _| said.clone());
        github("tr").until(tr, |_, _| said.clone());
    }
    // A part of the answer is better than none, but it is not everything.
    let some = |_: &str, about: &Value| {
        if about["args"][1] != "graphql" {
            return Ok(done(1, r#"{"message": "no"}"#, "gh: Resource not accessible (HTTP 403)"));
        }
        let mut all: Value = serde_json::from_str(gh(about)["out"].as_str().unwrap()).unwrap();
        all["data"]["issues"] = Value::Null;
        Ok(done(1, all, "gh: Resource protected by organization SAML enforcement."))
    };
    let words = github("en").until("This is not everything", some);
    assert!(has(&words, "Notifications cannot be read") && has(&words, "example/shop #12"), "{words:?}");
}

// ---- changes ----

#[test]
fn what_lies_around_is_told_from_what_is_in_order() {
    let trial = Trial::new("changes", world("en"), json!({}), json!({}));
    let words = trial.until_all(&["1 in order · 1 without git", "5 not committed"], |_, about| Ok(git(about)));
    assert!(has(&words, "2 not pushed") && has(&words, "refunds"), "{words:?}");
    assert!(!has(&words, "site"), "nothing is open there: {words:?}");
    trial.press("What it is: shop");
    let words = trial.until("Refund a whole order", nothing);
    let files = [
        "refunds and totals.rs",
        "src/payments/",
        "Ölçü notları.md",
        "Cargo.lock",
        "conflict",
        "gone.txt",
        "deleted",
        "new folder/",
    ];
    assert!(files.iter().all(|file| words.iter().any(|one| one == file)) && !has(&words, "old D name"), "{words:?}");
}

#[test]
fn an_agent_that_stops_is_looked_after_and_no_other() {
    let state = |state: &str| {
        let mut world = world("en");
        world["terminals"][0]["state"] = state.into();
        world
    };
    let trial = Trial::new("changes", state("working"), json!({}), json!({}));
    trial.until_all(&["1 in order · 1 without git", "5 not committed"], |_, about| Ok(git(about)));
    trial.asked.borrow_mut().clear();
    trial.say(Say::World(state("waiting")));
    let (_, about) = trial.call("exec");
    assert_eq!(about["folder"], "C:/code/shop");
    trial.calls(Duration::from_millis(300));
    assert_eq!(trial.asked.borrow().len(), 1, "{:?}", trial.asked.borrow());
}

#[test]
fn what_keeps_git_from_answering_is_said_plainly() {
    let new = |language: &str| Trial::new("changes", world(language), json!({}), json!({}));
    let missing = |_: &str, _: &Value| Err("the program `git` was not found".to_owned());
    new("en").until("Install it from git-scm.com", missing);
    new("tr").until("git-scm.com adresinden kur", missing);
    let one = |_: &str, about: &Value| if about["folder"] == "C:/code/shop" { missing("", about) } else { Ok(git(about)) };
    let words = new("en").until("This folder cannot be opened", one);
    assert!(!has(&words, "git-scm"), "{words:?}");
    let slow = |_: &str, _: &Value| Err("`git` took too long, or said too much".to_owned());
    new("en").until("git took too long here", slow);
    // An older git cannot be told not to fetch: it is asked only where nothing is missing.
    let part = |of: &'static str| {
        move |_: &str, about: &Value| {
            let has = |word: &str| about["args"].as_array().unwrap().iter().any(|arg| arg == word);
            Ok(match () {
                () if has("--no-lazy-fetch") => done(129, "", "unknown option: --no-lazy-fetch"),
                () if about["folder"] != "C:/code/shop" => git(about),
                () if has("config") => done(0, format!("local\0{of}\0local\0remote.origin.url\0"), ""),
                () => panic!("it was asked: {about}"),
            })
        }
    };
    for of in ["remote.origin.promisor", "remote.origin.partialclonefilter", "extensions.partialclone"] {
        new("en").until("This git is too old to look here", part(of));
    }
    let words = new("en").until("5 not committed", |_, about| {
        let old = about["args"].as_array().unwrap().iter().any(|arg| arg == "--no-lazy-fetch");
        Ok(if old { done(129, "", "unknown option") } else { git(about) })
    });
    assert!(!has(&words, "too old"), "{words:?}");
    let owner = "fatal: detected dubious ownership in repository at 'C:/code/shop'\nTo add an exception\n";
    let other = |_: &str, about: &Value| Ok(if about["folder"] == "C:/code/shop" { done(128, "", owner) } else { git(about) });
    new("en").until("git could not look here: fatal: detected dubious ownership", other);
}

/// A repository whose settings name programs. Each one leaves a mark when it is started.
struct Trap(PathBuf);

impl Trap {
    fn new(name: &str) -> Trap {
        let root = std::env::temp_dir().join(format!("weavr-gallery-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for folder in ["marks", "shop/sub"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        let trap = Trap(root);
        trap.git(&["init", "-q", "-b", "main"]);
        trap.write("a.txt", "one\n");
        trap.write("sub/b.txt", "two\n");
        trap.git(&["add", "."]);
        trap.git(&["commit", "-q", "-m", "First"]);
        trap
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join("shop").join(name), text).unwrap();
    }

    /// The same file with another time: only its content tells git whether it changed.
    fn touch(&self, name: &str) {
        let file = std::fs::File::options().write(true).open(self.0.join("shop").join(name)).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000)).unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        let mut git = Command::new("git");
        git.args(["-c", "user.name=deniz", "-c", "user.email=deniz@example.com", "-c", "core.autocrlf=false"]);
        let out = git.args(args).current_dir(self.0.join("shop")).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// A program that leaves this mark, as git finds it on every system.
    fn program(&self, mark: &str, at: &str) -> String {
        let path = |path: PathBuf| path.display().to_string().replace('\\', "/");
        let file = self.0.join("shop/.git").join(at);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!("#!/bin/sh\necho x > '{}'\n", path(self.0.join("marks").join(mark)))).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        path(file)
    }

    fn marks(&self) -> Vec<String> {
        let all = std::fs::read_dir(self.0.join("marks")).unwrap();
        let mut all: Vec<_> = all.map(|one| one.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }

    /// A watcher, a hook, a check of signatures, and a file that has changed.
    fn set(&self) {
        let signed = self.git(&["cat-file", "commit", "HEAD"]);
        let name = "gpgsig -----BEGIN PGP SIGNATURE-----\n \n abc\n -----END PGP SIGNATURE-----";
        self.write(".git/signed", &(signed.replacen("\n\n", &format!("\n{name}\n\n"), 1) + "\n"));
        let commit = self.git(&["hash-object", "-t", "commit", "-w", ".git/signed"]);
        self.git(&["update-ref", "HEAD", &commit]);
        self.git(&["config", "remote.origin.url", "https://github.com/example/shop"]);
        self.git(&["config", "log.showSignature", "true"]);
        self.git(&["config", "gpg.program", &self.program("check", "check.sh")]);
        self.git(&["config", "core.fsmonitor", &self.program("watch", "watch.sh")]);
        self.write("a.txt", "changed\n");
        // Git notes that nothing changed in it, and would tell the hook.
        self.touch("sub/b.txt");
        self.program("hook", "hooks/post-index-change");
    }

    /// A piece is missing, and what fetches it is a program.
    fn set_missing(&self) {
        self.write("sub/b.txt", "more\n");
        self.git(&["add", "sub/b.txt"]);
        let tree = self.git(&["rev-parse", "HEAD:sub"]);
        std::fs::remove_file(self.0.join("shop/.git/objects").join(&tree[..2]).join(&tree[2..])).unwrap();
        self.git(&["config", "core.repositoryformatversion", "1"]);
        self.git(&["config", "extensions.partialClone", "origin"]);
        self.git(&["config", "remote.origin.promisor", "true"]);
        self.git(&["config", "protocol.ext.allow", "always"]);
        let fetch = format!("ext::sh {}", self.program("fetch", "fetch.sh"));
        self.git(&["config", "remote.origin.url", &fetch]);
    }

    /// The missing piece is in a file beside it, and a hook hears that it came.
    fn set_beside(&self) {
        let bundle = self.0.join("first.bundle").display().to_string().replace('\\', "/");
        self.git(&["bundle", "create", &bundle, "main"]);
        self.set_missing();
        self.git(&["config", "fetch.bundleURI", &bundle]);
        self.program("refs", "hooks/reference-transaction");
    }

    fn set_filter(&self) {
        let filter = format!("sh {}", self.program("filter", "filter.sh"));
        self.git(&["config", "filter.own.clean", &filter]);
        self.write(".gitattributes", "*.txt filter=own\n");
        self.touch("a.txt");
    }
}

impl Drop for Trap {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// With the real git, so that a new version of it that starts something else is noticed.
#[test]
fn git_starts_nothing_that_a_repository_names() {
    type Set = fn(&Trap);
    let traps: [(&str, Set, &[&str], &str); 4] = [
        ("watch", Trap::set, &["check", "hook", "watch"], "1 not pushed"),
        ("missing", Trap::set_missing, &["fetch"], "git could not look here:"),
        ("beside", Trap::set_beside, &["refs"], "git could not look here:"),
        ("filter", Trap::set_filter, &["filter"], "names programs of its own"),
    ];
    for (name, set, marks, words) in traps {
        // Plain git falls for it: the trap is a good one.
        let trap = Trap::new(name);
        set(&trap);
        trap.git(&["status"]);
        trap.git(&["log"]);
        assert!(marks.iter().all(|mark| trap.marks().iter().any(|one| one == mark)), "{name}: {:?}", trap.marks());

        let trap = Trap::new(name);
        set(&trap);
        let place = json!({"name": "shop", "folder": "C:/code/shop"});
        let world = json!({"language": "en", "theme": {}, "workspaces": [place], "terminals": []});
        let trial = Trial::new("changes", world, json!({}), json!({}));
        let seen =
            trial.until(words, |_, about| outside::exec(&serde_json::from_value(about.clone()).unwrap(), &trap.0.join("shop")));
        assert!(trap.marks().is_empty(), "{name}: {:?} {seen:?}", trap.marks());
        assert!(name != "watch" || has(&seen, "1 not committed"), "{seen:?}");
    }
}

// ---- snippets ----

#[test]
fn a_sentence_goes_to_the_chosen_agent_and_to_nobody_else() {
    let trial = Trial::new("snippets", world("en"), json!({}), json!({"sentences": ["Run all tests."]}));
    let last = || trial.asked.borrow().last().cloned().unwrap().1;
    trial.until("To api", nothing);
    trial.press("Run all tests.");
    trial.until("Given to api", nothing);
    assert_eq!(last(), json!({"terminal": "ses_1", "line": "Run all tests."}));
    trial.press("To api");
    trial.until("The agent in front", nothing);
    trial.press("cart-and-checkout-pages");
    trial.until("To cart-and-checkout-pages", nothing);
    trial.press("Run all tests.");
    trial.until("Given to cart-and-checkout-pages", nothing);
    assert_eq!(last()["terminal"], "ses_2");
    // It ends. The one in front does not get what was meant for it.
    let mut gone = world("en");
    gone["terminals"].as_array_mut().unwrap().remove(1);
    trial.say(Say::World(gone));
    trial.until("Choose the agent", nothing);
    trial.press("Run all tests.");
    trial.until("The agent in front", nothing);
    assert_eq!(trial.asked.borrow().len(), 2, "{:?}", trial.asked.borrow());
}

#[test]
fn a_sentence_that_is_taken_out_can_be_changed() {
    let trial = Trial::new("snippets", world("tr"), json!({}), json!({}));
    trial.until("Bütün testleri çalıştır", nothing);
    trial.press("Değiştirmek için çıkar: Bütün testleri çalıştır ve hangileri kalıyor söyle.");
    let (_, kept) = trial.call("keep");
    assert_eq!(kept["value"].as_array().unwrap().len(), 2);
    trial.calls(Duration::from_millis(300));
    assert_eq!(trial.words().last().unwrap(), "Bütün testleri çalıştır ve hangileri kalıyor söyle.", "it is in the field");
    trial.press_with("Yeni cümle", json!("  Yalnızca ödeme testlerini çalıştır. "));
    let (_, kept) = trial.call("keep");
    assert_eq!(kept["value"][2], "Yalnızca ödeme testlerini çalıştır.");
}

// ---- day ----

/// Runs a script beside `count.js` and reads what it says.
fn counted(script: &str) -> Value {
    let mut files = scripts("day");
    let head = "import { add, begin, dayOf, states, sum } from './count.js';
        const t = (state, id = '1', agent = 'Claude Code') => [{ id, name: 'api', workspace: 'shop', agent, state }];
        const day = begin(0);";
    files.insert("try.js".into(), format!("{head}\nconsole.log(JSON.stringify((() => {{ {script} }})()));"));
    let trial = Trial::with(Script { main: "try.js".into(), files }, Begin::default());
    serde_json::from_str(&trial.said()).unwrap()
}

#[test]
fn time_is_counted_only_while_it_was_seen() {
    let of = |script: &str| {
        counted(&format!(
            "{script} const {{ worked, waited, times, agents }} = sum(day); return [worked, waited, times, agents[0]?.finished ?? 0];"
        ))
    };
    let seen = "add(day, states(t('working')), t('waiting'), 30000); add(day, states(t('waiting')), t('background'), 20000);
        add(day, states(t('background')), t('done'), 10000); add(day, states(t('done')), t('done'), 50000);";
    assert_eq!(of(seen), json!([40000, 20000, 1, 1]));
    // The computer slept, the clock was set back, the app has just started, no agent is there.
    assert_eq!(of("add(day, states(t('working')), t('working'), 8 * 3600000);"), json!([0, 0, 0, 0]));
    assert_eq!(of("add(day, states(t('working')), t('working'), -5000);"), json!([0, 0, 0, 0]));
    assert_eq!(of("add(day, {}, t('waiting'), 5000);"), json!([0, 0, 0, 0]));
    assert_eq!(of("add(day, states(t('working', '1', null)), t('working', '1', null), 5000);"), json!([0, 0, 0, 0]));
    // Opened again under its name it is the same line.
    let again =
        "add(day, states(t('working')), t('working'), 1000); add(day, states(t('working', '2')), t('working', '2'), 1000);
        return sum(day).agents.length;";
    assert_eq!(counted(again), 1);
    // The day is the one on the clock of this computer, not that of Greenwich.
    assert_eq!(counted("return dayOf(new Date(2026, 11, 5, 0, 30));"), "2026-12-05");
}

#[test]
fn seven_days_are_kept_and_can_be_looked_at() {
    let one = json!({"name": "api", "workspace": "shop", "agent": "Claude Code", "worked": 7_500_000, "waited": 1_500_000, "times": 4, "finished": 3});
    let day = json!({"since": 0, "agents": {"a": one}});
    let days: BTreeMap<_, _> = (1..=9).map(|n| (format!("2020-01-0{n}"), day.clone())).collect();
    let trial = Trial::new("day", world("en"), json!({}), json!(days));
    let mut gone = Vec::new();
    trial.until("No agent has worked yet", |_, about| {
        gone.extend(about.get("value").is_none().then(|| about["key"].as_str().unwrap().to_owned()));
        Ok(Value::Null)
    });
    assert_eq!(gone, ["2020-01-01", "2020-01-02", "2020-01-03"]);
    trial.press("The day before");
    let words = trial.until("2020-01-09", nothing);
    assert!(has(&words, "Worked 2 h 5 min · finished 3 times") && has(&words, "Waited for you 25 min · 4 times"), "{words:?}");
    assert!(has(&words, "Counted only while Weavr is open"), "{words:?}");
}
