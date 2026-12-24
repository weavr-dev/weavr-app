//! What Windows, task managers and virus scanners read from the program itself.
#![cfg(all(windows, target_env = "msvc"))]
#![allow(clippy::unwrap_used)]

#[test]
fn it_says_whose_it_is_and_asks_for_no_more_rights() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_weavr-app")).unwrap();
    assert!(program.windows(9).any(|part| part == b"asInvoker"), "no manifest");
    let script = "$v = (Get-Item -LiteralPath $env:PROGRAM).VersionInfo; \
                  $v.CompanyName, $v.ProductName, $v.FileDescription, $v.FileVersion, $v.ProductVersion, $v.OriginalFilename";
    let said = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("PROGRAM", env!("CARGO_BIN_EXE_weavr-app"))
        .output()
        .unwrap();
    let said = String::from_utf8(said.stdout).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(said.lines().collect::<Vec<_>>(), ["Weavr", "Weavr", "Weavr", version, version, "weavr-app.exe"]);
}
