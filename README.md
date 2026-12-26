<img src="assets/weavr.svg" width="96" alt="Weavr logo">

# Weavr App

The desktop app of [Weavr](https://weavr.dev), for Windows 10 and 11. It shows the terminals and coding agents of all your workspaces in one window: who works, who waits for you, who is done. Close the window and everything keeps running.

![The app in dark colours: workspaces and terminals on the left, one of them waiting for you, what the team shares below, tabs above, and two terminals side by side](docs/pictures/agents.png)

**Status: an early version,** for Windows on x86-64. It works, and things still change. It is not signed yet, so Windows may ask before it opens the app for the first time.

## What it does

- **One look tells who needs you.** Every terminal has a sign and a word for what its agent does, and an icon for which agent it is. The bars above the list are in the order of the list. `Ctrl+Shift+G` goes to the next one. Windows tells you too, without showing what the terminal says.
- **Workspaces.** A workspace is a project folder with its tabs and panes, the same ones that the `weavr` command shows in a terminal.
- **Things stay where you put them.** Drag tabs and workspaces to the place you want, or move them with their menu and the command list, a tab also with `Ctrl+Shift+PageUp` and `Ctrl+Shift+PageDown`. Nothing moves by itself. The left column and the team's part in it are as large as you drag them.
- **Pin what you go back to.** A terminal of any workspace can stand at the top of the list: from its menu, or dragged there.
- **Your agents learn to use Weavr.** When an agent runs that does not have the Weavr skill, a line offers to install it. Nothing is installed without your click.
- **Keyboard first.** `F1` finds every terminal and every command. All of it works with the mouse as well.
- **Questions from teammates.** A teammate can ask the agent in a terminal that you shared. You see who asks and what they may do, and nothing leaves your computer before you agree.
- **Make it yours.** [Write a mod](docs/mods.md) that adds a panel, commands or notices, or a theme that changes the whole look. Install what others published from the gallery in the settings. A mod runs in a sandbox and says what it wants before you turn it on.
- **Dark and light, English and Turkish,** as Windows is set until you choose, and larger when text is larger in Windows.

You need no account. An account is only for working with a team.

| | |
| --- | --- |
| ![A teammate's question over the terminals, in light colours](docs/pictures/question.png) | ![Sharing a terminal: with whom, what, for how long, and what they can and cannot do](docs/pictures/share.png) |
| A teammate asks. You decide. | Sharing says in words what it allows. |

The people, workspaces and agents in the pictures are made up. The icon of an agent is that of its own program where it is installed with one, else letters.

## How it fits together

The app is a surface. Terminals, agents, permissions and accounts belong to the Weavr core, a local service that runs in the background; the app talks to it over a private local channel and holds no credentials and no rules of its own. App and core are installed together, and each can be fixed without the other.

## Build

You need Windows 10 or 11, Rust through [rustup](https://rustup.rs) (it takes the version in `rust-toolchain.toml`), the MSVC build tools and the Windows SDK:

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"   # no separate runtime to install
cargo build --release
```

[`core/`](core/README.md) holds a copy of the two crates of the core that the app uses. They describe the local channel; the core itself is not needed to build.

At start the app looks for the core program, `weavr-core.exe`, next to itself, then at `WEAVR_CORE`. `weavr-app --version` prints the build.

To try it beside a Weavr that you use, give it a home of its own: set `WEAVR_HOME` to an empty folder.

## Install and update

One line in PowerShell installs all of Weavr for the current user, without administrator rights:

```powershell
powershell -c "irm https://weavr.dev/app.ps1 | iex"
```

It runs weavr.dev's own installer for the core and the `weavr` command, checks the app against the SHA-256 in its release list, puts it beside them into `%LOCALAPPDATA%\Programs\weavr`, and adds Weavr to the Start menu and to the list of installed apps. After that the core renews itself and the app once a day; the settings show it and can turn it off. A running core is never ended, and the app says when a new one is there.

`packaging/windows/test-app.ps1` tries the installer and the uninstaller with a web server, a folder and a registry key of its own. The workflow builds the release: a zip that holds only `weavr-app.exe`, with its SHA-256, and the two scripts as weavr.dev serves them (`app.ps1` and `app-uninstall.ps1`).

## Code signing policy

The Windows programs of Weavr are not signed yet. Signing is planned through [SignPath.io](https://about.signpath.io), with a certificate of the [SignPath Foundation](https://signpath.org). Only releases will be signed, built by the workflow of this repository from the source in it.

Maintainer, reviewer and approver: [@AquaReqia](https://github.com/AquaReqia). Every signed release will be approved by hand.

**Privacy.** The app opens no connection by itself. The core it comes with opens one: once a day it asks weavr.dev for a newer version of both and installs it. The request says nothing about you, your terminals or your projects, and `weavr update --off` turns it off. Every other connection begins with something you do:

- After `weavr login` your computer stays connected to app.weavr.dev until `weavr logout`. The server keeps your GitHub account, the names of your computers and your teams, the permissions you gave, and for each question who asked whom and when. While you are connected it also knows the names, descriptions and states of the terminals you shared. Questions, answers and messages between you and your teammates pass through it; it does not store their text. A terminal of yours that you open in a browser passes through encrypted, so the server cannot read it.
- The app loads the public list of mods from weavr.dev when you ask for it, and a mod from GitHub when you bring it in. A mod reaches only the addresses, and starts only the programs, that you agreed to when you turned it on.
- The AI tools you run in Weavr make connections of their own; what those send is up to them.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Licensed under [Apache-2.0](LICENSE); [NOTICE](NOTICE) says what else is in the program.
