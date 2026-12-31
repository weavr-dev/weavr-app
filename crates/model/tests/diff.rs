#![allow(clippy::unwrap_used, clippy::panic)]
use std::path::PathBuf;

use weavr_app_model::diff::{Kind, Row, Shown, all_new, numstat, rows, split, trees, unified};

#[test]
fn every_checkout_is_found_with_its_branch() {
    let said = "worktree /code/shop\nHEAD 1\nbranch refs/heads/main\n\nworktree /code/shop-fix\nHEAD 2\nbranch refs/heads/fix/a\n\nworktree /code/loose\nHEAD 3\ndetached\n\nworktree /code/gone\nHEAD 4\nprunable gone\n\n";
    let found: Vec<_> = trees(said).into_iter().map(|tree| (tree.folder, tree.branch)).collect();
    let of = |folder: &str, branch: Option<&str>| (PathBuf::from(folder), branch.map(str::to_owned));
    assert_eq!(found, [of("/code/shop", Some("main")), of("/code/shop-fix", Some("fix/a")), of("/code/loose", None)]);
}

#[test]
fn counts_are_read_also_of_renamed_files_and_of_those_that_are_not_text() {
    let files = numstat("3\t1\ta.rs\x000\t0\t\x00old.rs\x00new.rs\x00-\t-\tlogo.png\x00");
    let found: Vec<_> = files.iter().map(|f| (f.path.as_str(), f.from.as_deref(), f.added, f.removed)).collect();
    assert_eq!(
        found,
        [("a.rs", None, Some(3), Some(1)), ("new.rs", Some("old.rs"), Some(0), Some(0)), ("logo.png", None, None, None)]
    );
}

const PATCH: &str = "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -40,3 +40,4 @@ fn x\n const user = find(id);\n-if (user) return;\n+if (!user) return;\n+log(user.id);\n }\n@@ -60 +61 @@\n-\told\r\n+\tnew\r\n\\ No newline at end of file\n";

#[test]
fn a_patch_has_its_numbers_its_gaps_and_the_words_that_changed() {
    let rows = rows(PATCH);
    let seen: Vec<_> = rows
        .iter()
        .map(|row| match row {
            Row::Gap(n) => format!("gap {n}"),
            Row::Line(l) => format!("{:?} {:?} {:?} {}", l.kind, l.old, l.new, l.text),
        })
        .collect();
    assert_eq!(
        seen,
        [
            "gap 39",
            "Same Some(40) Some(40) const user = find(id);",
            "Removed Some(41) None if (user) return;",
            "Added None Some(41) if (!user) return;",
            "Added None Some(42) log(user.id);",
            "Same Some(42) Some(43) }",
            "gap 17",
            "Removed Some(60) None     old",
            "Added None Some(61)     new",
        ]
    );
    let Row::Line(came) = &rows[3] else { panic!() };
    assert_eq!(came.marks.iter().map(|at| &came.text[at.clone()]).collect::<Vec<_>>(), ["!"]);
    let Row::Line(tabbed) = &rows[8] else { panic!() };
    assert_eq!((tabbed.raw.as_str(), tabbed.kind), ("\tnew", Kind::Added));
    // Nothing in common: the ground says it.
    assert!(tabbed.marks.is_empty());
}

#[test]
fn side_by_side_what_came_stands_beside_what_went() {
    let rows = rows(PATCH);
    assert_eq!(unified(&rows).len(), rows.len());
    assert_eq!(
        split(&rows),
        [
            Shown::Gap(39),
            Shown::Two(Some(1), Some(1)),
            Shown::Two(Some(2), Some(3)),
            Shown::Two(None, Some(4)),
            Shown::Two(Some(5), Some(5)),
            Shown::Gap(17),
            Shown::Two(Some(7), Some(8)),
        ]
    );
}

#[test]
fn a_new_file_is_new_from_its_first_line() {
    assert_eq!(all_new("a\nb\n").len(), 2);
    assert!(all_new("").is_empty());
}

#[test]
fn what_is_drawn_has_no_signs_that_turn_words_round_and_no_endless_line() {
    let long = "x".repeat(5000);
    let rows = all_new(&format!("a\u{202e}b\n{long}\n"));
    let Row::Line(turned) = &rows[0] else { panic!() };
    assert_eq!((turned.text.as_str(), turned.raw.as_str()), ("ab", "a\u{202e}b"));
    let Row::Line(cut) = &rows[1] else { panic!() };
    assert_eq!((cut.text.chars().count(), cut.raw.len()), (2001, 5000));
}
