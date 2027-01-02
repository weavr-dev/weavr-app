//! The changes of the checkouts of a project, read with a real git from a repository made for it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod support;

use std::path::{Path, PathBuf};
use std::process::Command as Program;

use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
use support::*;
use weavr_app::git::{self, Diff};
use weavr_app::ui::changes::{AGAIN, Chosen};
use weavr_app::ui::shell::Shell;
use weavr_app_model::keymap::Command;
use weavr_app_model::settings::Settings;
use weavr_app_model::sides::Side;

fn run(folder: &Path, words: &[&str]) {
    let mut git = Program::new("git");
    git.args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"]);
    let done = git.args(words).current_dir(folder).output().unwrap();
    assert!(done.status.success(), "{words:?}: {}", String::from_utf8_lossy(&done.stderr));
}

/// A repository with a second checkout: one change that is committed there, one that is not, and a
/// new file in the first one.
struct Repository(PathBuf);

impl Repository {
    fn new(name: &str) -> Repository {
        let root = std::env::temp_dir().join(format!("weavr-app-changes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let main = root.join("shop");
        std::fs::create_dir_all(&main).unwrap();
        // Git names a folder by its whole path; on Windows that has another form than ours.
        let main = if cfg!(windows) { main } else { main.canonicalize().unwrap() };
        run(&main, &["init", "-q", "-b", "main"]);
        std::fs::write(main.join("login.ts"), "const user = find(id);\nif (user) return;\n").unwrap();
        run(&main, &["add", "."]);
        run(&main, &["commit", "-qm", "start"]);
        run(&main, &["worktree", "add", "-q", "-b", "fix/login", "../shop-fix"]);
        let fix = main.parent().unwrap().join("shop-fix");
        std::fs::write(fix.join("login.ts"), "const user = find(id);\nif (!user) return;\n").unwrap();
        run(&fix, &["commit", "-qam", "fix"]);
        std::fs::write(fix.join("pay.ts"), "pay();\n").unwrap();
        std::fs::write(main.join("notes.md"), "a note\n").unwrap();
        Repository(main)
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
    }
}

/// What is committed in a checkout and what is not, both against where it left the main line.
#[test]
fn every_checkout_shows_what_the_main_line_does_not_have() {
    let shop = Repository::new("read");
    let repos = git::look(std::slice::from_ref(&shop.0), &[]);
    assert_eq!(repos.len(), 1);
    let seen: Vec<_> = repos[0]
        .checkouts
        .iter()
        .map(|one| (one.branch.clone().unwrap(), one.files.iter().map(|f| (f.path.clone(), f.new)).collect::<Vec<_>>()))
        .collect();
    let file = |path: &str, new| (path.to_owned(), new);
    assert_eq!(
        seen,
        [
            ("main".to_owned(), vec![file("notes.md", true)]),
            ("fix/login".to_owned(), vec![file("login.ts", false), file("pay.ts", true)]),
        ]
    );
    let fix = &repos[0].checkouts[1];
    let Diff::Rows(rows) = git::diff(&fix.folder, &fix.base, &fix.files[0]) else { panic!("no rows") };
    assert_eq!(rows.len(), 3);
}

/// What a repository names for git to run is not started.
#[test]
fn a_program_that_a_repository_names_is_not_started() {
    let shop = Repository::new("closed");
    let mark = shop.0.join("../ran");
    run(&shop.0, &["config", "filter.x.clean", &format!("touch '{}'; cat", mark.display())]);
    std::fs::write(shop.0.join(".gitattributes"), "* filter=x\n").unwrap();
    std::fs::write(shop.0.join("login.ts"), "other\n").unwrap();
    let repos = git::look(std::slice::from_ref(&shop.0), &[]);
    assert!(repos[0].checkouts.iter().all(|one| one.closed && one.files.is_empty()));
    assert!(!mark.exists());
}

const FOLLOWS: std::time::Duration = std::time::Duration::from_millis(600);

fn same(a: &Path, b: &Path) -> bool {
    a.canonicalize().unwrap() == b.canonicalize().unwrap()
}

fn there(cx: &mut VisualTestContext, selector: &str) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(selector.to_owned().leak()).is_some()
}

fn chosen(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (String, bool) {
    shell.read_with(cx, |s, _| {
        let changes = s.changes.as_ref().expect("closed");
        (changes.diff().map(|(of, _)| of.path.clone()).unwrap_or_default(), changes.is_read())
    })
}

fn click_on(cx: &mut VisualTestContext, selector: &str) {
    cx.run_until_parked();
    let place = cx.debug_bounds(selector.to_owned().leak()).unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(place.center(), Modifiers::default());
    cx.run_until_parked();
}

/// The smallest of pictures, one red dot, as a PNG file holds it.
const PICTURE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0,
    0, 13, 73, 68, 65, 84, 120, 218, 99, 56, 97, 99, 243, 31, 0, 5, 80, 2, 64, 11, 123, 81, 78, 0, 0, 0, 0, 73, 69, 78, 68, 174,
    66, 96, 130,
];

/// A file that is not text, when it is a picture, is shown as one; what is neither text nor a
/// picture still says so.
#[gpui::test]
fn a_picture_is_shown_for_a_file_that_is_not_text(cx: &mut TestAppContext) {
    let shop = Repository::new("picture");
    let folder = shop.0.clone();
    std::fs::write(folder.join("logo.png"), PICTURE).unwrap();
    std::fs::write(folder.join("heap.bin"), [0, 159, 146, 150, 0, 0, 0, 0, 1]).unwrap();
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        let mut one = fake.look.workspaces[0].clone();
        (one.path, one.updated_at_ms) = (folder.clone(), 0);
        fake.look.workspaces.push(one);
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    fake.run(cx);
    click_on(cx, "changes button");
    fake.run(cx);
    click_on(cx, "changes-all");
    cx.executor().advance_clock(FOLLOWS);
    fake.run(cx);
    assert!(there(cx, "changed logo.png") && there(cx, "changed heap.bin"));
    click_on(cx, "changed logo.png");
    fake.run(cx);
    assert!(there(cx, "changes picture"), "the picture is shown");
    assert_eq!(chosen(&shell, cx).0, "logo.png");
    // Another file and back before that one was read: the picture is there again.
    shell.update_in(cx, |s, window, cx| {
        let picture = s.changes.as_ref().and_then(|changes| changes.diff()).expect("none").0.clone();
        let other = Chosen { path: "heap.bin".into(), ..picture.clone() };
        s.choose_change(other, window, cx);
        s.choose_change(picture, window, cx);
    });
    fake.run(cx);
    assert!(there(cx, "changes picture"), "the picture is back");

    // What git says of the file stays the same, but the file does not: it is looked at anew.
    std::fs::write(folder.join("logo.png"), [0, 159, 146, 150]).unwrap();
    cx.executor().advance_clock(AGAIN);
    fake.run(cx);
    assert!(!there(cx, "changes picture"), "it is no picture any more");
    std::fs::write(folder.join("logo.png"), PICTURE).unwrap();
    cx.executor().advance_clock(AGAIN);
    fake.run(cx);
    assert!(there(cx, "changes picture"), "it is one again");

    click_on(cx, "changed heap.bin");
    fake.run(cx);
    assert!(!there(cx, "changes picture"), "of a file that is no picture");
    shell.read_with(cx, |s, _| {
        let changes = s.changes.as_ref().expect("closed");
        assert!(matches!(changes.diff().map(|(_, diff)| diff), Some(Diff::NotText)));
    });
    assert!(there(cx, "says changes.not_text"));

    // A small file that says it holds 64 million pixels.
    let mut large = b"BM".to_vec();
    for part in [54, 0, 54, 40, 8_000, 8_000, 1 | 24 << 16, 0, 0, 0, 0, 0, 0u32] {
        large.extend(part.to_le_bytes());
    }
    std::fs::write(folder.join("heap.bin"), large).unwrap();
    cx.executor().advance_clock(AGAIN);
    fake.run(cx);
    assert!(there(cx, "says changes.too_large") && !there(cx, "changes picture"));
}

/// The list stands beside the terminals, which go on. A file lies over them until one of them takes
/// the keyboard again.
#[gpui::test]
fn the_list_stands_beside_the_terminals_and_a_tab_leads_back(cx: &mut TestAppContext) {
    let shop = Repository::new("window");
    let folder = shop.0.clone();
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        let mut one = fake.look.workspaces[0].clone();
        (one.path, one.updated_at_ms) = (folder.clone(), 0);
        fake.look.workspaces.push(one);
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    shell.update_in(cx, |s, window, cx| s.choose(&id(1), window, cx));
    fake.run(cx);
    fake.typed(1);
    let button = cx.debug_bounds("changes button").unwrap();
    assert!(button.left() > px(1200.), "{button:?}");
    click_on(cx, "changes button");
    fake.run(cx);
    assert!(!there(cx, "changed notes.md"), "of another project");
    click_on(cx, "changes-all");
    cx.executor().advance_clock(FOLLOWS);
    fake.run(cx);
    assert!(there(cx, "changed notes.md") && there(cx, "changed login.ts") && there(cx, "changed pay.ts"));
    assert!(!there(cx, "changes file"), "nothing covers the terminals yet");
    cx.simulate_input("ls");
    fake.run(cx);
    assert_eq!(fake.typed(1), "ls", "the keyboard stays with the terminal");

    click_on(cx, "changed notes.md");
    fake.run(cx);
    let (file, list) = (cx.debug_bounds("changes file").unwrap(), cx.debug_bounds("changes list").unwrap());
    assert!(file.right() <= list.left() + px(1.) && file.top() >= button.bottom(), "{file:?} {list:?}");
    assert_eq!(chosen(&shell, cx), ("notes.md".to_owned(), true));
    press(cx, "down");
    fake.run(cx);
    assert_eq!(chosen(&shell, cx).0, "login.ts");

    // A line is chosen with the mouse and copied; dragged, several.
    let copy = if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" };
    let at = point(file.left() + px(200.), file.top() + px(50.));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at + point(px(0.), px(19.)), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at + point(px(0.), px(19.)), MouseButton::Left, Modifiers::default());
    press(cx, copy);
    let copied = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    assert_eq!(copied, "const user = find(id);\nif (user) return;");

    // The tab that is in front already leads back, and so does Esc.
    click_on(cx, "tab 0");
    assert!(!there(cx, "changes file") && there(cx, "changes list"));
    click_on(cx, "changed pay.ts");
    press(cx, "escape");
    assert!(!there(cx, "changes file"));
    click_on(cx, "changed pay.ts");
    click_on(cx, "back to terminals");
    cx.simulate_input("x");
    fake.run(cx);
    assert_eq!(fake.typed(1), "x", "nothing went to a terminal while it was covered");

    // What closes a tab closes the file that covers it, and leaves the tab.
    click_on(cx, "changed pay.ts");
    let tabs = shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.tabs.len());
    shell.update_in(cx, |s, window, cx| s.run(Command::CloseTab, window, cx));
    assert!(!there(cx, "changes file"));
    assert_eq!(shell.read_with(cx, |s, _| s.open.as_ref().unwrap().layout.tabs.len()), tabs);

    // A file that loses its changes while it is read stays, and is not swapped for another.
    click_on(cx, "changed pay.ts");
    std::fs::remove_file(shop.0.parent().unwrap().join("shop-fix/pay.ts")).unwrap();
    cx.executor().advance_clock(AGAIN);
    fake.run(cx);
    assert!(there(cx, "changes file") && !there(cx, "changed pay.ts"));
    press(cx, "escape");

    click_on(cx, "repo shop");
    assert!(!there(cx, "changed login.ts"), "put away");
    click_on(cx, "repo shop");
    assert!(there(cx, "changed login.ts"));
    shell.update_in(cx, |s, window, cx| s.set(window, cx, |s| s.changes_beside = true));
    fake.run(cx);
    assert!(fake.kept().changes_beside);
    click_on(cx, "changes button");
    assert!(!there(cx, "changes list"));
    // In a narrow window the tabs and the signs need the whole title bar.
    cx.simulate_resize(size(px(640.), px(420.)));
    assert!(!there(cx, "changes button"));
}

/// Of another project only the checkout is listed in which something runs, and a folder that only
/// holds projects stands for them.
#[test]
fn other_work_of_another_project_is_left_out() {
    let shop = Repository::new("parts");
    let fix = shop.0.parent().unwrap().join("shop-fix");
    let repos = git::look(&[], std::slice::from_ref(&fix));
    let branches: Vec<_> = repos[0].checkouts.iter().map(|one| one.branch.clone().unwrap()).collect();
    assert_eq!(branches, ["fix/login"]);
    let above = shop.0.parent().unwrap().to_path_buf();
    assert!(!git::is_in_one(&above));
    assert_eq!(git::look(&[above], &[]).len(), 1);
}

/// The open workspace shows its own and what the agents started from it work on, also elsewhere, and
/// nothing of other projects.
#[gpui::test]
fn the_list_is_of_the_work_of_the_open_workspace(cx: &mut TestAppContext) {
    let (own, far) = (Repository::new("own"), Repository::new("other"));
    let started = far.0.parent().unwrap().join("shop-fix");
    let started_there = started.clone();
    let (mut fake, shell, cx) = at_work_after(cx, |fake| {
        let mut one = fake.look.workspaces[0].clone();
        (one.path, one.updated_at_ms) = (own.0.clone(), 0);
        fake.look.workspaces.push(one);
        let mut helper = session(9, "helper", API);
        (helper.started_by, helper.home, helper.workspace) = (Some(id(1)), Some(API.into()), started_there.clone());
        fake.look.sessions.push(helper);
    });
    cx.simulate_resize(size(px(1400.), px(800.)));
    click_on(cx, "changes button");
    fake.run(cx);
    assert!(there(cx, "changed login.ts") && there(cx, "changed pay.ts"), "what the helper does elsewhere");
    let listed: Vec<_> = shell.read_with(cx, |s, _| {
        let repos = s.changes.as_ref().unwrap().repos().unwrap().to_vec();
        repos
            .into_iter()
            .flat_map(|r| r.checkouts)
            .map(|c| (c.folder, c.files.into_iter().map(|f| f.path).collect::<Vec<_>>()))
            .collect()
    });
    assert_eq!(listed.len(), 1, "other work there, and the other project: {listed:?}");
    assert!(same(&listed[0].0, &started));
    assert_eq!(listed[0].1, ["login.ts", "pay.ts"]);
    assert!(shell.read_with(cx, |s, _| s.changes.is_some()));
}

/// What a repository has in its settings must not change what is read, and a name is no pattern.
#[test]
fn settings_and_odd_names_do_not_hide_or_mix_lines() {
    let shop = Repository::new("odd");
    let main = &shop.0;
    for (name, words) in [("a[1].txt", "one\n\ntwo\n"), ("a1.txt", "other\n")] {
        std::fs::write(main.join(name), words).unwrap();
    }
    run(main, &["add", "."]);
    run(main, &["commit", "-qm", "odd"]);
    run(main, &["config", "diff.suppressBlankEmpty", "true"]);
    std::fs::write(main.join("a[1].txt"), "one\n\nTWO\n").unwrap();
    std::fs::write(main.join("a1.txt"), "OTHER\n").unwrap();
    // A checkout inside another is no file of it.
    run(main, &["worktree", "add", "-q", "-b", "inside", ".trees/inside"]);
    let repos = git::look(std::slice::from_ref(main), &[]);
    // Git writes a folder's name in another form than ours on Windows.
    let here = repos[0].checkouts.iter().find(|one| same(&one.folder, main)).unwrap();
    assert!(here.files.iter().all(|file| !file.path.ends_with('/')), "{:?}", here.files);
    let file = here.files.iter().find(|file| file.path == "a[1].txt").unwrap();
    let Diff::Rows(rows) = git::diff(&here.folder, &here.base, file) else { panic!("no rows") };
    let seen: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            git::Row::Line(line) => Some(line.text.clone()),
            git::Row::Gap(_) => None,
        })
        .collect();
    assert_eq!(seen, ["one", "", "two", "TWO"]);
}

/// The list takes the place of the parts at the right: the terminals keep their size, and nothing of
/// those parts can be typed into unseen.
#[gpui::test]
fn the_list_stands_instead_of_the_parts_at_the_right(cx: &mut TestAppContext) {
    let shop = Repository::new("over");
    let folder = shop.0.clone();
    let settings = Settings { talk_side: Some(Side::Right), ..Settings::default() };
    let (mut fake, _shell, cx) = window_with(settings, cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.project(API, tab_with(1), 10);
    fake.look.sessions = vec![session(1, "api", API)];
    let mut one = fake.look.workspaces[0].clone();
    (one.path, one.updated_at_ms) = (folder, 0);
    fake.look.workspaces.push(one);
    fake.log_in();
    fake.wrote(&[("elif", true, "Good morning")]);
    fake.show(cx);
    fake.run(cx);
    assert!(there(cx, "messages beside"));
    let before = fake.sizes_of(1);
    click_on(cx, "changes button");
    fake.run(cx);
    assert!(there(cx, "changes list") && !there(cx, "messages beside"));
    assert_eq!(fake.sizes_of(1), before, "no terminal has another size");
    click_on(cx, "changes button");
    fake.run(cx);
    assert!(there(cx, "messages beside") && !there(cx, "changes list"));
    assert_eq!(fake.sizes_of(1), before);
}

/// Esc goes back one layer: from the file to the list, then closes the list, brings the parts at
/// the right back and gives the keyboard to the terminal.
#[gpui::test]
fn escape_goes_from_the_file_to_the_list_to_the_terminal(cx: &mut TestAppContext) {
    let shop = Repository::new("layers");
    let folder = shop.0.clone();
    let settings = Settings { talk_side: Some(Side::Right), ..Settings::default() };
    let (mut fake, _shell, cx) = window_with(settings, cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.project(API, tab_with(1), 10);
    fake.look.sessions = vec![session(1, "api", API)];
    let mut one = fake.look.workspaces[0].clone();
    (one.path, one.updated_at_ms) = (folder, 0);
    fake.look.workspaces.push(one);
    fake.log_in();
    fake.wrote(&[("elif", true, "Good morning")]);
    fake.show(cx);
    fake.run(cx);
    assert!(there(cx, "messages beside"));
    let before = fake.sizes_of(1);

    cx.simulate_input("ls");
    fake.run(cx);
    assert_eq!(fake.typed(1), "ls", "the terminal has the keyboard first");

    click_on(cx, "changes button");
    click_on(cx, "changes-all");
    cx.executor().advance_clock(FOLLOWS);
    fake.run(cx);
    assert!(there(cx, "changes list") && !there(cx, "messages beside"));

    // A file takes the keyboard and covers the terminals.
    click_on(cx, "changed login.ts");
    fake.run(cx);
    assert!(there(cx, "changes file") && there(cx, "changes list"));
    press(cx, "escape");
    fake.run(cx);
    assert!(!there(cx, "changes file") && there(cx, "changes list"), "the file closes and the list stays");
    cx.simulate_input("x");
    fake.run(cx);
    assert_eq!(fake.typed(1), "", "the keyboard stays with the list, not the terminal");

    press(cx, "escape");
    fake.run(cx);
    assert!(!there(cx, "changes list") && there(cx, "messages beside"), "the list closes and the panel comes back");
    assert_eq!(fake.sizes_of(1), before, "no terminal has another size");
    cx.simulate_input("pwd");
    fake.run(cx);
    assert_eq!(fake.typed(1), "pwd", "the terminal has the keyboard again");
}

/// The list can be opened while the terminal keeps the keyboard; Esc closes it there too and does
/// not go to the terminal.
#[gpui::test]
fn escape_closes_the_list_when_the_terminal_keeps_the_keyboard(cx: &mut TestAppContext) {
    let shop = Repository::new("keeps-keyboard");
    let folder = shop.0.clone();
    let (mut fake, shell, cx) = window_with(Settings::default(), cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    fake.project(API, tab_with(1), 10);
    fake.look.sessions = vec![session(1, "api", API)];
    let mut one = fake.look.workspaces[0].clone();
    (one.path, one.updated_at_ms) = (folder, 0);
    fake.look.workspaces.push(one);
    fake.log_in();
    fake.wrote(&[("elif", true, "Good morning")]);
    fake.show(cx);
    fake.run(cx);

    cx.simulate_input("ls");
    fake.run(cx);
    assert_eq!(fake.typed(1), "ls");

    shell.update_in(cx, |s, window, cx| s.run(Command::Changes, window, cx));
    cx.executor().advance_clock(FOLLOWS);
    fake.run(cx);
    assert!(there(cx, "changes list"));
    cx.simulate_input("x");
    fake.run(cx);
    assert_eq!(fake.typed(1), "x", "the keyboard stays with the terminal");

    press(cx, "escape");
    fake.run(cx);
    assert!(!there(cx, "changes list"));
    assert_eq!(fake.typed(1), "", "the Esc did not reach the terminal");
    cx.simulate_input("pwd");
    fake.run(cx);
    assert_eq!(fake.typed(1), "pwd");
}

/// Nor is a program that the settings of a submodule name, also where the repository asks git to
/// compare inside it.
#[test]
fn a_program_that_a_submodule_names_is_not_started() {
    let shop = Repository::new("inner");
    let part = Repository::new("part");
    let main = &shop.0;
    let from = part.0.to_str().unwrap();
    run(main, &["-c", "protocol.file.allow=always", "submodule", "add", "-q", from, "part"]);
    run(main, &["commit", "-qm", "part"]);
    let inner = main.join("part");
    let mark = main.parent().unwrap().join("ran-inside");
    run(&inner, &["config", "diff.x.textconv", &format!("touch '{}'; cat", mark.display())]);
    std::fs::write(inner.join(".gitattributes"), "* diff=x\n").unwrap();
    std::fs::write(inner.join("login.ts"), "changed\n").unwrap();
    run(&inner, &["add", "."]);
    run(&inner, &["commit", "-qm", "inside"]);
    run(main, &["config", "diff.submodule", "diff"]);
    for checkout in &git::look(std::slice::from_ref(main), &[])[0].checkouts {
        for file in &checkout.files {
            git::diff(&checkout.folder, &checkout.base, file);
        }
    }
    assert!(!mark.exists());
}
