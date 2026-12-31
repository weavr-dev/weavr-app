//! Every command and its keys, once. Shortcuts, the command list, menus and tooltips read this
//! table, so they cannot disagree.
//!
//! A key taken here is taken from the program in the terminal. So: `Ctrl+Shift` with a letter,
//! `Ctrl` with a digit, Tab, comma, plus or minus, `Ctrl+Alt` with an arrow, `Ctrl+Shift` with a
//! page key, and F1, which can be given back.

use weavr_types::Direction;

use crate::mac::MAC;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

impl From<Side> for Direction {
    fn from(side: Side) -> Direction {
        match side {
            Side::Left => Direction::Left,
            Side::Right => Direction::Right,
            Side::Up => Direction::Up,
            Side::Down => Direction::Down,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Command {
    Commands,
    NextWaiting,
    NewTerminal,
    NewShellTab,
    SplitRight,
    SplitBelow,
    Alone,
    RenameTerminal,
    Describe,
    Share,
    /// To the top of the list, or back from there.
    Pin,
    /// Closes the pane or the tab and ends nothing.
    ToBackground,
    ClosePane,
    EndProgram,
    RenameTab,
    CloseTab,
    /// Brings back what was closed a moment ago, or puts back what was moved last. The sides of the
    /// window are moved without a project, too.
    TakeBack,
    CloseEndedTabs,
    ContinueAll,
    NextTab,
    PreviousTab,
    GoToTab(u8),
    /// The tab in front, to the left or to the right.
    MoveTab(Side),
    /// Takes the pane in hand, to be carried with the arrows; and the whole tab.
    CarryPane,
    CarryTab,
    /// To the pinned tabs, or away from them. Not [`Command::Pin`]: that is about the list.
    PinTab,
    /// A pane out of its tab, into one of its own.
    OwnTab,
    /// A pane beside the next one at that side, or beside all where there is none.
    MovePane(Side),
    /// The open project, up or down.
    MoveProject(Side),
    Focus(Side),
    Grow(Side),
    FocusTree,
    ToggleColumn,
    /// The list and the panels of mods as they were at first, or as the chosen design has them.
    UsualPlaces,
    OpenProject,
    Questions,
    Team,
    /// What the checkouts of the projects have changed.
    Changes,
    CutBrowsers,
    Settings,
    Find,
    /// To the prompt before the text in sight that was sent to the agent, and to the one after it.
    EarlierPrompt,
    LaterPrompt,
    /// Pins the line it is about beside its terminal, or takes that pin away (`marks-1`).
    PinLine,
    /// The list of the pinned lines.
    Places,
    Copy,
    Paste,
    LargerText,
    SmallerText,
}

/// What must be there for a command to make sense.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    Nothing,
    Project,
    /// A pane with a running terminal.
    Terminal,
}

pub struct Entry {
    pub command: Command,
    pub keys: &'static [&'static str],
    /// Its words in the catalog.
    pub text: &'static str,
    pub needs: Needs,
}

const fn entry(command: Command, keys: &'static [&'static str], text: &'static str, needs: Needs) -> Entry {
    Entry { command, keys, text, needs }
}

/// In the order of the command list.
pub const TABLE: &[Entry] = &[
    entry(Command::NextWaiting, &["Ctrl+Shift+G"], "cmd.next_waiting", Needs::Nothing),
    entry(Command::NewTerminal, &["Ctrl+Shift+N"], "cmd.new_terminal", Needs::Project),
    entry(Command::NewShellTab, &["Ctrl+Shift+T"], "cmd.new_shell_tab", Needs::Project),
    entry(Command::SplitRight, &["Ctrl+Shift+D"], "cmd.split_right", Needs::Terminal),
    entry(Command::SplitBelow, &["Ctrl+Shift+E"], "cmd.split_below", Needs::Terminal),
    entry(Command::Alone, &["Ctrl+Shift+Z"], "cmd.alone", Needs::Terminal),
    entry(Command::RenameTerminal, &["Ctrl+Shift+R"], "cmd.rename_terminal", Needs::Terminal),
    entry(Command::Describe, &[], "cmd.describe", Needs::Terminal),
    entry(Command::Share, &["Ctrl+Shift+S"], "cmd.share", Needs::Terminal),
    entry(Command::Pin, &[], "cmd.pin", Needs::Terminal),
    // Also one without a terminal.
    entry(Command::CarryPane, &["Ctrl+Shift+Y"], "cmd.carry_pane", Needs::Project),
    entry(Command::OwnTab, &[], "cmd.own_tab", Needs::Project),
    entry(Command::MovePane(Side::Left), &[], "cmd.move_pane_left", Needs::Project),
    entry(Command::MovePane(Side::Right), &[], "cmd.move_pane_right", Needs::Project),
    entry(Command::MovePane(Side::Up), &[], "cmd.move_pane_up", Needs::Project),
    entry(Command::MovePane(Side::Down), &[], "cmd.move_pane_down", Needs::Project),
    entry(Command::ToBackground, &[], "cmd.background", Needs::Terminal),
    entry(Command::ClosePane, &["Ctrl+Shift+W"], "cmd.close_pane", Needs::Project),
    entry(Command::EndProgram, &["Ctrl+Shift+X"], "cmd.end_program", Needs::Terminal),
    entry(Command::OpenProject, &["Ctrl+Shift+O"], "cmd.open_project", Needs::Nothing),
    entry(Command::RenameTab, &[], "cmd.rename_tab", Needs::Project),
    entry(Command::CloseTab, &[], "cmd.close_tab", Needs::Project),
    entry(Command::TakeBack, &[], "cmd.take_back", Needs::Nothing),
    entry(Command::CloseEndedTabs, &[], "cmd.close_ended_tabs", Needs::Project),
    entry(Command::ContinueAll, &[], "cmd.continue_all", Needs::Project),
    entry(Command::NextTab, &["Ctrl+Tab"], "cmd.next_tab", Needs::Project),
    entry(Command::PreviousTab, &["Ctrl+Shift+Tab"], "cmd.previous_tab", Needs::Project),
    entry(Command::CarryTab, &[], "cmd.carry_tab", Needs::Project),
    entry(Command::MoveTab(Side::Left), &["Ctrl+Shift+PageUp"], "cmd.move_tab_left", Needs::Project),
    entry(Command::MoveTab(Side::Right), &["Ctrl+Shift+PageDown"], "cmd.move_tab_right", Needs::Project),
    entry(Command::PinTab, &[], "cmd.pin_tab", Needs::Project),
    entry(Command::MoveProject(Side::Up), &[], "cmd.move_project_up", Needs::Project),
    entry(Command::MoveProject(Side::Down), &[], "cmd.move_project_down", Needs::Project),
    entry(Command::Questions, &["Ctrl+Shift+Q"], "cmd.questions", Needs::Nothing),
    entry(Command::Team, &["Ctrl+Shift+M"], "cmd.team", Needs::Nothing),
    entry(Command::Changes, &[], "cmd.changes", Needs::Project),
    entry(Command::Settings, &["Ctrl+,"], "cmd.settings", Needs::Nothing),
    entry(Command::ToggleColumn, &["Ctrl+Shift+B"], "cmd.toggle_column", Needs::Nothing),
    entry(Command::UsualPlaces, &[], "cmd.usual_places", Needs::Nothing),
    entry(Command::FocusTree, &["Ctrl+Shift+L"], "cmd.focus_tree", Needs::Nothing),
    entry(Command::CutBrowsers, &["Ctrl+Shift+K"], "cmd.cut_browsers", Needs::Nothing),
    entry(Command::Find, &["Ctrl+Shift+F"], "cmd.find", Needs::Project),
    entry(Command::EarlierPrompt, &[], "cmd.earlier_prompt", Needs::Terminal),
    entry(Command::LaterPrompt, &[], "cmd.later_prompt", Needs::Terminal),
    entry(Command::PinLine, &["Ctrl+Shift+H"], "cmd.pin_line", Needs::Project),
    entry(Command::Places, &[], "cmd.places", Needs::Project),
    entry(Command::Copy, &["Ctrl+Shift+C"], "cmd.copy", Needs::Terminal),
    entry(Command::Paste, &["Ctrl+Shift+V"], "cmd.paste", Needs::Terminal),
    // The second is the same key without Shift on many keyboards.
    entry(Command::LargerText, &["Ctrl++", "Ctrl+="], "cmd.larger_text", Needs::Nothing),
    entry(Command::SmallerText, &["Ctrl+-"], "cmd.smaller_text", Needs::Nothing),
    entry(Command::Focus(Side::Left), &["Ctrl+Alt+Left"], "cmd.focus_left", Needs::Project),
    entry(Command::Focus(Side::Right), &["Ctrl+Alt+Right"], "cmd.focus_right", Needs::Project),
    entry(Command::Focus(Side::Up), &["Ctrl+Alt+Up"], "cmd.focus_up", Needs::Project),
    entry(Command::Focus(Side::Down), &["Ctrl+Alt+Down"], "cmd.focus_down", Needs::Project),
    entry(Command::Grow(Side::Left), &["Ctrl+Alt+Shift+Left"], "cmd.narrower", Needs::Project),
    entry(Command::Grow(Side::Right), &["Ctrl+Alt+Shift+Right"], "cmd.wider", Needs::Project),
    entry(Command::Grow(Side::Up), &["Ctrl+Alt+Shift+Up"], "cmd.lower", Needs::Project),
    entry(Command::Grow(Side::Down), &["Ctrl+Alt+Shift+Down"], "cmd.higher", Needs::Project),
    entry(Command::Commands, &["F1", "Ctrl+Shift+P"], "cmd.commands", Needs::Nothing),
    entry(Command::GoToTab(0), &["Ctrl+1"], "cmd.go_to_tab", Needs::Project),
    entry(Command::GoToTab(1), &["Ctrl+2"], "cmd.go_to_tab", Needs::Project),
    entry(Command::GoToTab(2), &["Ctrl+3"], "cmd.go_to_tab", Needs::Project),
    entry(Command::GoToTab(3), &["Ctrl+4"], "cmd.go_to_tab", Needs::Project),
    entry(Command::GoToTab(4), &["Ctrl+5"], "cmd.go_to_tab", Needs::Project),
    entry(Command::GoToTab(5), &["Ctrl+6"], "cmd.go_to_tab", Needs::Project),
    entry(Command::GoToTab(6), &["Ctrl+7"], "cmd.go_to_tab", Needs::Project),
    entry(Command::GoToTab(7), &["Ctrl+8"], "cmd.go_to_tab", Needs::Project),
    entry(Command::GoToTab(8), &["Ctrl+9"], "cmd.go_to_tab", Needs::Project),
];

/// What Cmd does on a Mac, besides the keys of [`TABLE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacCommand {
    Quit,
    /// The app, and the window into the Dock.
    Hide,
    Minimise,
    Copy,
    Paste,
    /// In a field.
    Cut,
    SelectAll,
    /// A command of [`TABLE`], wherever the keyboard is.
    Run(Command),
}

pub const MAC_TABLE: &[(MacCommand, &str)] = &[
    (MacCommand::Quit, "Cmd+Q"),
    (MacCommand::Hide, "Cmd+H"),
    (MacCommand::Minimise, "Cmd+M"),
    (MacCommand::Copy, "Cmd+C"),
    (MacCommand::Paste, "Cmd+V"),
    (MacCommand::Cut, "Cmd+X"),
    (MacCommand::SelectAll, "Cmd+A"),
    (MacCommand::Run(Command::NewShellTab), "Cmd+T"),
    (MacCommand::Run(Command::CloseTab), "Cmd+W"),
    (MacCommand::Run(Command::NewTerminal), "Cmd+N"),
    (MacCommand::Run(Command::OpenProject), "Cmd+O"),
    (MacCommand::Run(Command::SplitRight), "Cmd+D"),
    (MacCommand::Run(Command::ToggleColumn), "Cmd+B"),
    (MacCommand::Run(Command::Commands), "Cmd+P"),
    (MacCommand::Run(Command::Find), "Cmd+F"),
    (MacCommand::Run(Command::Settings), "Cmd+,"),
    (MacCommand::Run(Command::LargerText), "Cmd++"),
    // The same key without Shift on many keyboards.
    (MacCommand::Run(Command::LargerText), "Cmd+="),
    (MacCommand::Run(Command::SmallerText), "Cmd+-"),
    (MacCommand::Run(Command::GoToTab(0)), "Cmd+1"),
    (MacCommand::Run(Command::GoToTab(1)), "Cmd+2"),
    (MacCommand::Run(Command::GoToTab(2)), "Cmd+3"),
    (MacCommand::Run(Command::GoToTab(3)), "Cmd+4"),
    (MacCommand::Run(Command::GoToTab(4)), "Cmd+5"),
    (MacCommand::Run(Command::GoToTab(5)), "Cmd+6"),
    (MacCommand::Run(Command::GoToTab(6)), "Cmd+7"),
    (MacCommand::Run(Command::GoToTab(7)), "Cmd+8"),
    (MacCommand::Run(Command::GoToTab(8)), "Cmd+9"),
];

/// The command of a key pressed with Cmd and nothing else.
pub fn mac_command(mac: bool, key: &str) -> Option<MacCommand> {
    let named = |keys: &str| keys.strip_prefix("Cmd+").is_some_and(|k| k.eq_ignore_ascii_case(key));
    MAC_TABLE.iter().find(|(_, keys)| mac && named(keys)).map(|(command, _)| *command)
}

impl MacCommand {
    /// The one of [`TABLE`] that does the same.
    fn command(self) -> Option<Command> {
        match self {
            MacCommand::Copy => Some(Command::Copy),
            MacCommand::Paste => Some(Command::Paste),
            MacCommand::Run(command) => Some(command),
            MacCommand::Quit | MacCommand::Hide | MacCommand::Minimise | MacCommand::Cut | MacCommand::SelectAll => None,
        }
    }
}

impl Command {
    /// Done to one terminal: the one it was asked for, not whichever has the keyboard by then.
    pub fn is_for_terminal(self) -> bool {
        use Command::*;
        matches!(
            self,
            SplitRight
                | SplitBelow
                | Alone
                | RenameTerminal
                | Describe
                | Share
                | CarryPane
                | OwnTab
                | MovePane(_)
                | ToBackground
                | ClosePane
                | EndProgram
                | Find
                | EarlierPrompt
                | LaterPrompt
                | PinLine
                | Places
                | Copy
                | Paste
        )
    }

    pub fn is_for_tab(self) -> bool {
        matches!(self, Command::RenameTab | Command::CloseTab | Command::CarryTab | Command::PinTab | Command::MoveTab(_))
    }

    /// Other words for it, as people type them into the command list: a text of the catalog.
    pub fn words(self) -> Option<&'static str> {
        use Command::*;
        Some(match self {
            NextWaiting => "words.attention",
            NewTerminal => "words.new_terminal",
            NewShellTab => "words.new_tab",
            SplitRight => "words.split_right",
            SplitBelow => "words.split_below",
            Alone => "words.alone",
            RenameTerminal | RenameTab => "words.rename",
            Describe => "words.describe",
            Share => "words.share",
            Pin => "words.pin",
            PinTab => "words.pin_tab",
            ToBackground => "words.background",
            TakeBack => "words.take_back",
            ClosePane | CloseTab => "words.close",
            CloseEndedTabs => "words.close_ended",
            EndProgram => "words.end",
            ContinueAll => "words.continue",
            Questions => "words.questions",
            Team => "words.messages",
            Changes => "words.changes",
            OpenProject => "words.project",
            Settings => "words.settings",
            ToggleColumn | FocusTree => "words.column",
            UsualPlaces => "words.usual_places",
            CutBrowsers => "words.cut",
            Find => "words.find",
            EarlierPrompt | LaterPrompt => "words.prompts",
            PinLine | Places => "words.places",
            Copy => "words.copy",
            Paste => "words.paste",
            LargerText | SmallerText => "words.font",
            Grow(_) => "words.grow",
            CarryPane | CarryTab | MoveTab(_) | OwnTab | MovePane(_) | MoveProject(_) => "words.move",
            Commands | NextTab | PreviousTab | GoToTab(_) | Focus(_) => return None,
        })
    }

    pub const ALL: &[Command] = &[
        Command::Commands,
        Command::NextWaiting,
        Command::NewTerminal,
        Command::NewShellTab,
        Command::SplitRight,
        Command::SplitBelow,
        Command::Alone,
        Command::RenameTerminal,
        Command::Describe,
        Command::Share,
        Command::Pin,
        Command::CarryPane,
        Command::OwnTab,
        Command::MovePane(Side::Left),
        Command::MovePane(Side::Right),
        Command::MovePane(Side::Up),
        Command::MovePane(Side::Down),
        Command::ToBackground,
        Command::ClosePane,
        Command::EndProgram,
        Command::RenameTab,
        Command::CloseTab,
        Command::TakeBack,
        Command::CloseEndedTabs,
        Command::ContinueAll,
        Command::NextTab,
        Command::PreviousTab,
        Command::GoToTab(0),
        Command::CarryTab,
        Command::MoveTab(Side::Left),
        Command::MoveTab(Side::Right),
        Command::PinTab,
        Command::MoveProject(Side::Up),
        Command::MoveProject(Side::Down),
        Command::Focus(Side::Left),
        Command::Focus(Side::Right),
        Command::Focus(Side::Up),
        Command::Focus(Side::Down),
        Command::Grow(Side::Left),
        Command::Grow(Side::Right),
        Command::Grow(Side::Up),
        Command::Grow(Side::Down),
        Command::FocusTree,
        Command::ToggleColumn,
        Command::UsualPlaces,
        Command::OpenProject,
        Command::Questions,
        Command::Team,
        Command::Changes,
        Command::CutBrowsers,
        Command::Settings,
        Command::Find,
        Command::EarlierPrompt,
        Command::LaterPrompt,
        Command::PinLine,
        Command::Places,
        Command::Copy,
        Command::Paste,
        Command::LargerText,
        Command::SmallerText,
    ];

    /// Its keys, on a Mac first those with Cmd.
    pub fn keys(self, mac: bool) -> Vec<&'static str> {
        let with_cmd = MAC_TABLE.iter().filter(|(c, _)| mac && c.command() == Some(self)).map(|(_, keys)| *keys);
        let usual = TABLE.iter().filter(|e| e.command == self).flat_map(|e| e.keys);
        with_cmd.chain(usual.copied()).collect()
    }

    /// Its main shortcut as people read it, arrows as arrows. Empty when it has none.
    pub fn shortcut(self) -> String {
        self.shortcut_on(MAC)
    }

    pub fn shortcut_on(self, mac: bool) -> String {
        let mut shown = self.keys(mac).first().copied().unwrap_or_default().to_owned();
        for (name, arrow) in [("Left", "←"), ("Right", "→"), ("Up", "↑"), ("Down", "↓")] {
            if let Some(start) = shown.strip_suffix(name) {
                shown = format!("{start}{arrow}");
            }
        }
        shown
    }
}

/// A key press, with the key's name in lower case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord<'a> {
    pub key: &'a str,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// The command of a key press; `None` means it belongs to the program in the terminal.
pub fn command_for(chord: &Chord<'_>, f1: bool) -> Option<Command> {
    if chord.key == "f1" && !f1 {
        return None;
    }
    let mut name = String::new();
    for (held, part) in [(chord.ctrl, "Ctrl+"), (chord.alt, "Alt+"), (chord.shift, "Shift+")] {
        if held {
            name.push_str(part);
        }
    }
    // What Linux calls the keys of the number pad.
    name.push_str(match chord.key {
        "add" => "+",
        "subtract" => "-",
        key => key,
    });
    let hit = TABLE.iter().find(|e| e.keys.iter().any(|k| k.eq_ignore_ascii_case(&name)));
    hit.map(|e| e.command)
}
