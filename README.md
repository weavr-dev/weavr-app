<img src="assets/weavr.svg" width="96" alt="Weavr logo">

# Weavr App

The desktop app of [Weavr](https://weavr.dev), for Windows 10 and 11. It shows the terminals and coding agents of all your projects in one window: who works, who waits for you, who is done. Close the window and everything keeps running.

![The app in dark colours: projects and terminals on the left, one of them marked as waiting for you, and two terminals side by side](docs/pictures/agents.png)

**Status: in development.** There is no release yet.

## What it does

- **One look tells who needs you.** Every terminal has a sign and a word for what its agent does, and those that wait come first. `Ctrl+Shift+G` goes to the next one. Windows tells you too, without showing what the terminal says.
- **Tabs and panes** per project, the same ones that the `weavr` command shows in a terminal.
- **Keyboard first.** `F1` finds every terminal and every command. All of it works with the mouse as well.
- **Questions from teammates.** A teammate can ask the agent in a terminal that you shared. You see who asks and what they may do, and nothing leaves your computer before you agree.
- **Dark and light, English and Turkish,** and larger when text is larger in Windows.

You need no account. An account is only for working with a team.

| | |
| --- | --- |
| ![A teammate's question over the terminals, in light colours](docs/pictures/question.png) | ![Sharing a terminal: with whom, what, for how long, and what they can and cannot do](docs/pictures/share.png) |
| A teammate asks. You decide. | Sharing says in words what it allows. |

The people, projects and agents in the pictures are made up.

## How it fits together

The app is a surface. Terminals, agents, permissions and accounts belong to the Weavr core, a local service that runs in the background; the app talks to it over a private local channel and holds no credentials and no rules of its own. App and core are installed together, and each can be fixed without the other.

## Build

You need Windows 10 or 11, a current stable Rust with the MSVC build tools, and the Windows SDK:

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"   # no separate runtime to install
cargo build --release
```

[`core/`](core/README.md) holds a copy of the two crates of the core that the app uses. They describe the local channel; the core itself is not needed to build.

At start the app looks for the core program, `weavr-core.exe`, next to itself, then at `WEAVR_CORE`. `weavr-app --version` prints the build.

To try it beside a Weavr that you use, give it a home of its own: set `WEAVR_HOME` to an empty folder.

## Install and update

A package holds the app, the core and the `weavr` command, always of versions that belong together:

```powershell
python packaging/third_party.py THIRD-PARTY.txt Cargo.toml "<weavr repository>/Cargo.toml#weavr-core,weavr-cli"
powershell -File packaging/windows/package.ps1 -App <weavr-app.exe> -Core <folder with weavr-core.exe and weavr.exe> -Notices THIRD-PARTY.txt
```

Unpack it and start `install.cmd`. It installs for the current user, without administrator rights, into `%LOCALAPPDATA%\Programs\weavr`, adds Weavr to the Start menu and to the list of installed apps, and puts the command on the `PATH`. The same step updates: every file is checked first, a running core is never ended, and if something fails the version before is put back. New programs are used the next time the core and the app start; the app says so when a new one is there.

`packaging/windows/test-install.ps1` tests this in a folder of its own.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Licensed under [Apache-2.0](LICENSE); [NOTICE](NOTICE) says what else is in the program.
