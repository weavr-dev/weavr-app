# Contributing to Weavr App

The documentation of all Weavr parts is in the [`weavr` repository](https://github.com/weavr-dev/weavr): start with its [documentation index](https://github.com/weavr-dev/weavr/blob/main/docs/README.md), the [working guide](https://github.com/weavr-dev/weavr/blob/main/docs/kb/02-working-guide.md) and the [interface standards](https://github.com/weavr-dev/weavr/blob/main/docs/kb/30-interface-standards.md). Its [contribution rules](https://github.com/weavr-dev/weavr/blob/main/CONTRIBUTING.md) hold here too.

What is particular to this repository:

- **The app carries no rules.** It asks the core and words the answer. If something can only be done by reaching around the core, the core lacks a request; say so in an issue there.
- **Only `weavr-types` and `weavr-client`** may be used from the core. A test checks this. [`core/`](core/README.md) is a copy: what is missing there is changed in the `weavr` repository, and the copy is renewed.
- **Every text a person reads is in `locales/en.json` and `locales/tr.json`.** A test compares the two.
- **Every shortcut is in one table,** `crates/model/src/keymap.rs`.
- **Tests first.** What can be decided without a window lives in `crates/model` and has tests there.
- **Every text has room.** `tests/fit.rs` opens every window in both languages, small and with larger text. Give a new window a line there.
- **Look at it.** `tools/shot.ps1` takes a picture of the running window. Check dark and light, 1440x900 and 1000x700. `WEAVR_TEXT_SCALE=1.5` stands for the larger text of Windows.
- **Made-up data only** in tests and pictures: no real names, paths or terminals.

Before a pull request:

```powershell
cargo fmt --check -p weavr-app -p weavr-app-model
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

One test runs against a real core. It says that it was skipped unless `WEAVR_CORE` names a `weavr-core.exe`; it uses a folder of its own and never the Weavr you work with.
