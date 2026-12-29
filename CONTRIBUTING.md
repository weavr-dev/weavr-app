# Contributing to Weavr App

The documentation of all Weavr parts is in the [`weavr` repository](https://github.com/weavr-dev/weavr): start with its [documentation index](https://github.com/weavr-dev/weavr/blob/main/docs/README.md), the [working guide](https://github.com/weavr-dev/weavr/blob/main/docs/kb/02-working-guide.md) and the [interface standards](https://github.com/weavr-dev/weavr/blob/main/docs/kb/30-interface-standards.md). Its [contribution rules](https://github.com/weavr-dev/weavr/blob/main/CONTRIBUTING.md) hold here too.

What is particular to this repository:

- **The app carries no rules.** It asks the core and words the answer. If something can only be done by reaching around the core, the core lacks a request; say so in an issue there.
- **Only `weavr-types` and `weavr-client`** may be used from the core. A test checks this. [`core/`](core/README.md) is a copy: what is missing there is changed in the `weavr` repository, and the copy is renewed.
- **No unsafe code,** but for the calls to the taskbar in `crates/taskbar/src/windows.rs` ([ADR-0027](https://github.com/weavr-dev/weavr/blob/main/docs/kb/adr/0027-a-package-for-the-taskbar.md)). A test looks for it.
- **Every text a person reads is in `locales/en.json` and `locales/tr.json`.** A test compares the two.
- **Every shortcut is in one table,** `crates/model/src/keymap.rs`.
- **Tests first.** What can be decided without a window lives in `crates/model` and has tests there.
- **Every text has room.** `tests/fit.rs` opens every window in both languages, small and with larger text. Give a new window a line there.
- **Look at it.** `tools/shot.ps1` takes a picture of the running window. Check dark and light, 1440x900 and 1000x700. `WEAVR_TEXT_SCALE=1.5` stands for the larger text of Windows.
- **Made-up data only** in tests and pictures: no real names, paths or terminals.

## What runs on a pull request

If you are new here, a maintainer looks at the change first and then starts the checks. A pull request that conflicts with `main` gets none until the conflict is solved. The last check, `checks`, is the one that counts: it is green when all of these are. A change of documents alone (`docs/` and the Markdown files at the top) skips the systems.

| What | Where | The same on your computer |
| --- | --- | --- |
| The title is a [Conventional Commit](https://www.conventionalcommits.org), and no commit has a `Co-authored-by:` or `Generated with` line | | `git log main..` |
| Format | | `cargo fmt --check -p weavr-app -p weavr-app-model` |
| Lints | Windows, macOS, Linux | `cargo clippy --workspace --all-targets -- -D warnings` |
| Tests | Windows, macOS, Linux | `cargo test --workspace` |
| The program starts and names its build | Windows, macOS, Linux | `cargo run -- --version` |
| Licences, known vulnerabilities, where packages come from ([`deny.toml`](deny.toml)) | | `cargo deny check` |
| Installer and uninstaller | Windows | `powershell -File packaging\windows\test-app.ps1` |
| Installer and uninstaller, with small stand-ins | macOS | `sh packaging/macos/test-app.sh <install.sh of weavr>` |
| The release zip, with the licences of its parts | Windows | `cargo build --release` |

The summary of a run says how many tests ran on each system and names those that were skipped. A few are compiled on Windows only, such as `tests/fit.rs`, which measures with its fonts. The run also keeps the Windows program that was built from the change (`weavr-app-windows`), so that it can be tried. The Mac of the checks has an Intel processor; those with Apple silicon are too scarce at GitHub to wait for. After a release `mac.yml` builds it for both, opens it there and reads its window; it can also be started for a branch by hand, and then publishes nothing. New work is for Windows and macOS: a text that names Windows or `Ctrl` gets another one with `_mac`.

`rust-toolchain.toml` names the version of Rust; `rustup` takes it by itself. Run `cargo fetch --locked` once before the tests: `tests/standards.rs` looks at the packages of the other systems, without the network. On Linux the app compiles and its tests run, but it has no window there yet.

One test runs against a real core. It says that it was skipped unless `WEAVR_CORE` names a `weavr-core.exe`; it uses a folder of its own and never the Weavr you work with.
