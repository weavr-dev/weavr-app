//! What the app may be built from.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn packages() -> Vec<serde_json::Value> {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--offline", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo metadata");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let all: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    all["packages"].as_array().unwrap().clone()
}

/// The app speaks with the service through its contract and never links a part of it.
#[test]
fn only_the_two_contract_crates_of_the_core_are_used() {
    let packages = packages();
    let ours: BTreeSet<&str> = packages.iter().filter_map(|p| p["name"].as_str()).filter(|n| n.starts_with("weavr")).collect();
    assert_eq!(
        ours,
        BTreeSet::from(["weavr-app", "weavr-app-model", "weavr-app-mods", "weavr-app-taskbar", "weavr-client", "weavr-types"])
    );
}

fn files(folder: &Path, into: &mut Vec<PathBuf>) {
    for path in std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()) {
        if path.is_dir() {
            files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

/// WR-RS-08, ADR-0027: the calls to the taskbar are in one file of one small package. Everything
/// else, and so everything a mod can reach, keeps `forbid`, which no file can take back.
#[test]
fn unsafe_code_is_in_one_file_alone() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut manifests = vec![root.join("Cargo.toml")];
    manifests.extend(std::fs::read_dir(root.join("crates")).unwrap().map(|package| package.unwrap().path().join("Cargo.toml")));
    assert!(std::fs::read_to_string(&manifests[0]).unwrap().contains("[workspace.lints.rust]\nunsafe_code = \"forbid\""));
    let takes_over =
        |file: &PathBuf| std::fs::read_to_string(file).unwrap().replace('\r', "").contains("[lints]\nworkspace = true");
    let others: Vec<_> = manifests.iter().filter(|file| !takes_over(file)).collect();
    assert_eq!(others, [&root.join("crates").join("taskbar").join("Cargo.toml")]);

    let mut all = vec![root.join("build.rs")];
    ["src", "crates", "tests"].iter().for_each(|folder| files(&root.join(folder), &mut all));
    // Words of the language, and not a name with that word in it. Lines of comments do not count.
    let word = |line: &str| {
        let words = line.split(|c: char| !c.is_alphanumeric() && c != '_');
        !line.trim_start().starts_with("//") && words.into_iter().any(|word| word == "unsafe" || word == "unsafe_code")
    };
    let has = |file: &&PathBuf| std::fs::read_to_string(file).unwrap().lines().any(word);
    let itself = root.join("tests").join("standards.rs");
    let with: Vec<_> = all.iter().filter(has).filter(|file| **file != itself).collect();
    assert_eq!(with, [&root.join("crates").join("taskbar").join("src").join("windows.rs")]);
}

/// AC-15 of `mods-2`: somebody who wants a mod installs it. Nothing looks built in.
#[test]
fn no_mod_and_no_design_is_in_the_program() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = vec![root.join("build.rs")];
    ["src", "crates/model/src", "crates/mods/src"].iter().for_each(|folder| files(&root.join(folder), &mut all));
    assert!(all.len() > 50);
    for file in all.iter().filter(|file| file.exists()) {
        let text = std::fs::read_to_string(file).unwrap();
        let built_in = text.lines().find(|line| line.contains("include_") && line.contains("gallery"));
        assert_eq!(built_in, None, "{}", file.display());
        assert!(!text.contains("../gallery/"), "{}", file.display());
    }
}

#[test]
fn every_licence_can_be_combined_with_ours() {
    let copyleft = |licence: &str| ["GPL", "AGPL", "LGPL"].iter().any(|l| licence.contains(l));
    for package in packages() {
        let licence = package["license"].as_str().unwrap_or_default();
        // "MIT OR GPL" leaves the choice to us.
        let choices: Vec<&str> = licence.split(" OR ").flat_map(|l| l.split('/')).collect();
        assert!(!licence.is_empty() || package["license_file"].is_string(), "{} has no licence", package["name"]);
        assert!(choices.iter().any(|l| !copyleft(l)), "{}: {licence}", package["name"]);
    }
}

/// Without this part of the toolkit the window on a Mac opens and holds no words.
#[test]
fn a_mac_can_draw_text() {
    let out = Command::new(env!("CARGO"))
        .args(["tree", "--offline", "--locked", "--target", "aarch64-apple-darwin", "--edges", "normal", "--prefix", "none"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo tree");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let fonts = String::from_utf8_lossy(&out.stdout).lines().any(|line| line.starts_with("zed-font-kit "));
    assert!(fonts, "gpui_platform needs its feature font-kit");
}
