//! The one place that decides about what a mod asks for (ADR-0019). A call becomes something the
//! app can do, or a refusal in words for the author of the mod.
use std::fmt;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::gh;
use crate::keymap::Command;
use crate::mods::{Permissions, allowed_address, plain_line, plain_task, web_address};
use crate::text::printable;

/// The commands a mod may run, by their names for it. All of them only show something, or open
/// the place where the person decides.
pub const COMMANDS: &[(&str, Command)] = &[
    ("next-waiting", Command::NextWaiting),
    ("next-tab", Command::NextTab),
    ("previous-tab", Command::PreviousTab),
    ("commands", Command::Commands),
    ("new-terminal", Command::NewTerminal),
    ("open-project", Command::OpenProject),
    ("questions", Command::Questions),
    ("settings", Command::Settings),
    ("find", Command::Find),
    ("toggle-column", Command::ToggleColumn),
    ("alone", Command::Alone),
    ("larger-text", Command::LargerText),
    ("smaller-text", Command::SmallerText),
];

const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE"];
/// The largest body that is sent, and the largest text for the clipboard.
const LARGEST: usize = 1 << 20;
/// The longest task for a new agent.
const TASK: usize = 4000;

#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    /// Without a value the key goes.
    Keep {
        key: String,
        value: Option<Value>,
    },
    Show,
    Hide,
    Go(String),
    Run(Command),
    Open(String),
    Copy(String),
    Notify {
        title: String,
        body: String,
    },
    Send {
        terminal: String,
        line: String,
    },
    Start(Start),
    /// Which logins `gh` has.
    Logins,
    Fetch(Fetch),
    Exec(Exec),
}

/// An agent in a terminal of its own.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Start {
    /// What the tool is called for mods.
    pub agent: String,
    /// The folder of a workspace, or its name.
    pub workspace: String,
    pub name: Option<String>,
    pub task: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetch {
    pub address: String,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Exec {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub input: Option<String>,
    /// One of the person's workspaces; else the folder of the mod.
    pub folder: Option<String>,
    /// Only for `gh`: one of its logins instead of the active one.
    #[serde(default, rename = "as")]
    pub login: Option<String>,
}

/// Why a mod does not get something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    NoPermission(&'static str),
    NoPress,
    Address(String),
    Program(String),
    Wrong(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::NoPermission(name) => write!(f, "the permission `{name}` is missing"),
            Refused::NoPress => write!(f, "this works only right after the person pressed something in the mod"),
            Refused::Address(address) => write!(f, "`{address}` is not one of the addresses in permissions.net"),
            Refused::Program(program) => write!(f, "`{program}` is not one of the programs in permissions.run"),
            Refused::Wrong(what) => write!(f, "{what}"),
        }
    }
}

#[derive(Deserialize)]
struct Written {
    address: String,
    method: String,
    #[serde(default)]
    headers: Map<String, Value>,
    body: Option<String>,
}

fn fetch(about: &Value, may: &Permissions) -> Result<Call, Refused> {
    let Written { address, method, headers, body } = of(about)?;
    if !allowed_address(&address, &may.net) {
        return Err(Refused::Address(address));
    }
    let method = method.to_ascii_uppercase();
    if !METHODS.contains(&method.as_str()) {
        return Err(Refused::Wrong(format!("the method is none of {}", METHODS.join(", "))));
    }
    if body.as_ref().is_some_and(|body| body.len() > LARGEST) {
        return Err(Refused::Wrong("the body is too large".to_owned()));
    }
    let mut plain = Vec::new();
    for (name, value) in headers {
        let value = value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string());
        let named = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        // What the request itself is made of stays with whoever makes it.
        let ours = ["host", "content-length", "transfer-encoding", "connection"].iter().any(|n| name.eq_ignore_ascii_case(n));
        if !named || ours || value.chars().any(char::is_control) || value.len() > 8000 {
            return Err(Refused::Wrong(format!("the header `{}` cannot be sent", printable(&name))));
        }
        plain.push((name, value));
    }
    Ok(Call::Fetch(Fetch { address, method, headers: plain, body }))
}

fn of<T: serde::de::DeserializeOwned>(about: &Value) -> Result<T, Refused> {
    T::deserialize(about).map_err(|e| Refused::Wrong(e.to_string()))
}

/// `pressed`: the person pressed something in this mod a moment ago.
pub fn read(name: &str, about: &Value, may: &Permissions, pressed: bool) -> Result<Call, Refused> {
    let word = |key: &str| -> Result<String, Refused> {
        about[key].as_str().map(str::to_owned).ok_or_else(|| Refused::Wrong(format!("`{key}` is missing")))
    };
    let needs = |on: bool, permission| if on { Ok(()) } else { Err(Refused::NoPermission(permission)) };
    let by_a_press = || if pressed { Ok(()) } else { Err(Refused::NoPress) };
    let line =
        |text: &str, most: usize| printable(text).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(most).collect();
    Ok(match name {
        "keep" => Call::Keep { key: word("key")?, value: about.get("value").cloned() },
        // It takes room from the terminals.
        "show" => {
            by_a_press()?;
            Call::Show
        }
        "hide" => Call::Hide,
        "go" => {
            needs(may.terminals, "terminals")?;
            by_a_press()?;
            Call::Go(word("terminal")?)
        }
        "run" => {
            let wanted = word("command")?;
            let known = COMMANDS.iter().find(|(name, _)| *name == wanted);
            let names = || COMMANDS.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
            let (_, command) = known.ok_or_else(|| Refused::Wrong(format!("a mod may run only {}", names())))?;
            by_a_press()?;
            Call::Run(*command)
        }
        "open" => {
            let address = word("address")?;
            if web_address(&address).is_none() {
                return Err(Refused::Wrong("only an https:// address can be opened".to_owned()));
            }
            by_a_press()?;
            Call::Open(address)
        }
        "copy" => {
            by_a_press()?;
            Call::Copy(Some(word("text")?).filter(|t| t.len() <= LARGEST).ok_or_else(|| Refused::Wrong("too long".to_owned()))?)
        }
        "notify" => {
            needs(may.notify, "notify")?;
            Call::Notify { title: line(&word("title")?, 120), body: line(&word("body").unwrap_or_default(), 240) }
        }
        "send" => {
            needs(may.send, "send")?;
            let line = plain_line(&word("line")?);
            if line.is_empty() {
                return Err(Refused::Wrong("the line is empty".to_owned()));
            }
            // An agent runs such a line in its shell, without the questions it asks otherwise.
            if line.starts_with('!') {
                return Err(Refused::Wrong(
                    "a line cannot begin with `!`: an agent takes it for a command of its shell".to_owned(),
                ));
            }
            Call::Send { terminal: word("terminal")?, line }
        }
        "start" => {
            needs(may.act, "act")?;
            let start: Start = of(about)?;
            let task = plain_task(&start.task);
            // One that is cut in the middle would be another task.
            if task.is_empty() || task.chars().count() > TASK {
                return Err(Refused::Wrong(format!("a task has 1 to {TASK} signs")));
            }
            Call::Start(Start { task, ..start })
        }
        "fetch" => {
            needs(!may.net.is_empty(), "net")?;
            fetch(about, may)?
        }
        "logins" => {
            needs(may.logins, "logins")?;
            needs(may.run.iter().any(|program| gh::is_gh(program)), "run")?;
            Call::Logins
        }
        "exec" => {
            needs(!may.run.is_empty(), "run")?;
            let exec: Exec = of(about)?;
            if !may.run.contains(&exec.program) {
                return Err(Refused::Program(exec.program));
            }
            let is_gh = gh::is_gh(&exec.program);
            if let Some(login) = &exec.login {
                needs(may.logins, "logins")?;
                if !is_gh || !gh::login_is_good(login) {
                    return Err(Refused::Wrong("`as` is the name of a login, and only for `gh`".to_owned()));
                }
            }
            if is_gh {
                gh::for_a_mod(&exec.args).map_err(Refused::Wrong)?;
            }
            Call::Exec(exec)
        }
        other => return Err(Refused::Wrong(format!("Weavr does not know `{}`", printable(other)))),
    })
}
