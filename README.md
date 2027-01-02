<img src="assets/weavr.svg" width="96" alt="Weavr logo">

# Weavr App

The desktop app of [Weavr](https://weavr.dev), for Windows 10 and 11, with a preview for macOS. It shows the terminals and coding agents of all your workspaces in one window: who works, who waits for you, who is done. Close the window and everything keeps running.

![The app in dark colours: the agents of three workspaces on the left, one waiting for you, two working and one finished, what the team shares below, tabs above, one of them a shell, and two terminals side by side](docs/pictures/agents.png)

**Status: an early version,** for Windows on x86-64. It works, and things still change. It is not signed yet, so Windows may ask before it opens the app for the first time. On a Mac it is a **preview** for macOS 11 and later, Apple silicon and Intel: every build is started and looked at on a Mac at GitHub, but few people have worked with it yet. [Tell us how it goes](https://github.com/weavr-dev/weavr-app/issues).

## What it does

- **One look tells who needs you.** Every terminal has a sign and a word for what its agent does, and an icon for which agent it is. The bars above the list are in the order of the list. `Ctrl+Shift+G` goes to the next one. Windows tells you too, without showing what the terminal says.
- **Workspaces.** A workspace is a project folder with its tabs and panes, the same ones that the `weavr` command shows in a terminal.
- **Things stay where you put them.** Drag tabs and workspaces to the place you want, or move them with their menu and the command list, a tab also with `Ctrl+Shift+PageUp` and `Ctrl+Shift+PageDown`. A pane is taken by its header: it goes beside another pane, beside all of them, or into the row as a tab of its own, and a tab goes among the panes the same way. Rest on another tab for a moment to see its panes and put it there. Without the mouse, `Ctrl+Shift+Y` takes the pane in front: the arrows choose the place, Page Up and Page Down another tab, and Enter puts it there. The programs notice nothing until you let go. Nothing moves by itself. The list of terminals stands at the left or right and the panel of a mod at the left, right or bottom, as you drag them by their name or choose in their menu. The team's messages open over the terminals until you put them at a side the same way; there they stay open while you work, and small they show how many are new. "Put the sides back as usual" returns them, and each move can be undone. The list and the team's part in it are as large as you drag them. Made small, the list is a strip that still shows every terminal and which one waits for you; point at it and all of it opens over the terminals.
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

It runs weavr.dev's own installer for the core and the `weavr` command, checks the app against the SHA-256 in its release list, puts it beside them into `%LOCALAPPDATA%\Programs\weavr`, and adds Weavr to the Start menu and to the list of installed apps. After that the core renews itself and the app once a day; the settings show it and can turn it off. To install without that, set the environment variable `WEAVR_NO_AUTO_UPDATE` to `1` first. A running core is never ended, and the app says when a new one is there.

On a Mac, in a terminal:

```sh
curl -fsSL https://weavr.dev/app.sh | sh
```

It does the same: the three programs go into `~/.local/bin`, and `Weavr.app`, which opens the app, into the folder Applications in your home folder. `curl -fsSL https://weavr.dev/app-uninstall.sh | sh` removes them again and keeps your workspaces. macOS may ask once whether Weavr may read your Documents, Desktop or Downloads, when a terminal in it does, and again after an update.

`packaging/windows/test-app.ps1` tries the installer and the uninstaller with a web server, a folder and a registry key of its own. The workflow builds the release: a zip that holds only `weavr-app.exe`, with its SHA-256, and the two scripts as weavr.dev serves them (`app.ps1` and `app-uninstall.ps1`). For Macs `packaging/macos/test-app.sh` does it, and [`mac.yml`](.github/workflows/mac.yml) adds its builds to a release after it came out, so that Windows never waits for a Mac.

## Is this download genuine?

**The app and the programs that come with it are not signed.** Windows may therefore ask before it starts one, and names no publisher. A Mac does not open a file from here that a browser downloaded; the line above works.

**The SHA-256** tells whether a file arrived as it was published. The installers compare it by themselves and change nothing if it differs. For a file you downloaded by hand:

```powershell
certutil -hashfile file.zip SHA256
```

The value has to be the one that GitHub shows beside the file in the releases of [the app](https://github.com/weavr-dev/weavr-app/releases) or of [the core and the command](https://github.com/weavr-dev/weavr/releases). It finds a damaged or mixed-up file. It does not prove who built it.

**Proof of origin.** GitHub attests every build of the app from 1.0.13 on. With the [GitHub CLI](https://cli.github.com), `gh attestation verify <file> --repo weavr-dev/weavr-app` tells whether a workflow of this repository released that file. For the core and the command it is `--repo weavr-dev/weavr`, from 1.0.38 on. It wants you to log in to GitHub once, with `gh auth login`. It is not a signature for Windows or from Apple, so both go on as before.

**Who releases.** The [workflows](.github/workflows) of this repository build, test and publish every release of the app from the source in it, and those of [`weavr`](https://github.com/weavr-dev/weavr) do the same for the core and the command. In both, a change gets into `main` only through a pull request that a maintainer merges. Responsible for releases: [@AquaReqia](https://github.com/AquaReqia).

## What Weavr connects to

The app opens no connection by itself. The core it comes with looks for one thing: every hour it asks weavr.dev for a newer version of both. Only if there is one, it also asks github.com, and installs it if both name the same file. The requests say nothing about you, your terminals or your projects, and `weavr update --off` turns them off. Every other connection begins with something you do:

- After `weavr login` your computer stays connected to app.weavr.dev until `weavr logout`.
  - **What the server keeps:** your GitHub account, the names of your computers and your teams, the permissions you gave, and for each question who asked whom, about which terminal and when.
  - **What it knows while you are connected:** the names, descriptions and states of the terminals you shared.
  - **What passes through it:** questions, answers and messages between you and your teammates, and the names of the team commands you show them. It could read them on the way. It stores no questions, answers or names of commands. An encrypted message to somebody whose computer is off may wait there for up to three days. A terminal of yours that you open in a browser passes through encrypted, so the server cannot read it.
  - **Notices on your phone:** none before you turn them on in the phone app. Then your computer tells the server that one of its agents has finished or waits for you, not which one. **Settings → Remote access** ends that for a computer.
  - **Messages on your phone:** none before you allow it there for that phone. They come from your own computer, encrypted between the two, while it is on.
- If you say yes to the daily count, the core tells app.weavr.dev once a day the versions of both, your system and which mods from the public gallery are on, without an identifier. Without a yes nothing is sent. The answer can be changed under **Settings → Updates**, where you also see exactly what goes.
- The app loads the public list of mods and themes from weavr.dev when you open **Mods and themes** in the settings, the README and the pictures of one of them from there too when you open its page, and its files from GitHub when you install it. A mod reaches only the addresses, and starts only the programs, that you agreed to when you turned it on.
- The AI tools you run in Weavr make connections of their own; what those send is up to them.

More on this is in [the security document](https://github.com/weavr-dev/weavr/blob/main/docs/kb/60-security.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Licensed under [Apache-2.0](LICENSE); [NOTICE](NOTICE) says what else is in the program.
