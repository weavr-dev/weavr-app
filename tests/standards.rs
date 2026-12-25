//! What the app may be built from.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::collections::BTreeSet;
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
    assert_eq!(ours, BTreeSet::from(["weavr-app", "weavr-app-model", "weavr-app-mods", "weavr-client", "weavr-types"]));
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
