//! The small picture beside a terminal: which agent is in it. Where the agent's own program on
//! this computer has an icon it is that one, read when the app starts; else its logo in `assets`, or
//! letters in a colour. Its name is always there in words too.
use std::collections::HashMap;
use std::ffi::OsStr;
use std::sync::{Arc, LazyLock};

use gpui::{App, FontWeight, Global, Image, ImageFormat, SharedString, Stateful, div, img, prelude::*};
use weavr_app_model::program_icon;
use weavr_client::OtherTool;
use weavr_types::Provider;

use super::parts::{icon, tip};
use super::style::{c, theme, u};

/// By the agent's name.
#[derive(Default)]
pub struct AgentIcons(HashMap<String, Arc<Image>>);

impl Global for AgentIcons {}

/// Of the agents that are installed. It reads files, so not where the window is drawn.
pub fn installed() -> AgentIcons {
    let of = |tool: Provider| {
        // What starts something else through the command shell has the icon of another program.
        let path = weavr_client::find(tool).filter(|path| path.extension().is_some_and(|end| end.eq_ignore_ascii_case("exe")))?;
        let icon = program_icon::of(&mut std::fs::File::open(path).ok()?, tool.name())?;
        Some((tool.name().to_owned(), Arc::new(Image::from_bytes(ImageFormat::Ico, icon))))
    };
    AgentIcons(Provider::ALL.into_iter().filter_map(of).collect())
}

/// Those of agents that only the service knows how to start, with their names. It reads files too.
pub fn of_others(tools: &[OtherTool], path: &OsStr) -> Vec<(String, Arc<Image>)> {
    let of = |tool: &OtherTool| {
        let icon = program_icon::on(path, &tool.program, &tool.name)?;
        Some((tool.name.clone(), Arc::new(Image::from_bytes(ImageFormat::Ico, icon))))
    };
    tools.iter().filter_map(of).collect()
}

impl AgentIcons {
    pub fn add(&mut self, more: Vec<(String, Arc<Image>)>) {
        self.0.extend(more);
    }

    pub fn has(&self, agent: &str) -> bool {
        self.0.contains_key(agent)
    }
}

/// The agents with letters and a colour of their own, by the name that the service gives them.
const KNOWN: [(&str, &str, usize); 12] = [
    ("Claude Code", "Cl", 11),
    ("Antigravity", "Ag", 12),
    ("OpenCode", "Oc", 13),
    ("Codex", "Cx", 14),
    ("GitHub Copilot", "Cp", 9),
    ("Cursor", "Cu", 10),
    ("Cline", "Cn", 3),
    ("Gemini CLI", "Ge", 4),
    ("Qwen Code", "Qw", 5),
    ("Pi", "Pi", 2),
    ("Goose", "Go", 1),
    ("Kimi Code", "Ki", 6),
];

macro_rules! logo {
    ($name:literal) => {
        include_bytes!(concat!("../../assets/agents/", $name, ".png"))
    };
}

/// The logos of agents; `NOTICE` says where each is from. For a dark and for a light window.
const LOGOS: [(&str, &[u8], &[u8]); 11] = [
    ("Antigravity", logo!("antigravity"), logo!("antigravity")),
    ("Codex", logo!("codex-dark"), logo!("codex-light")),
    ("GitHub Copilot", logo!("copilot-dark"), logo!("copilot-light")),
    ("Cursor", logo!("cursor-dark"), logo!("cursor-light")),
    ("OpenCode", logo!("opencode"), logo!("opencode")),
    ("Cline", logo!("cline-dark"), logo!("cline-light")),
    ("Gemini CLI", logo!("gemini"), logo!("gemini")),
    ("Qwen Code", logo!("qwen"), logo!("qwen")),
    ("Pi", logo!("pi"), logo!("pi")),
    ("Goose", logo!("goose-dark"), logo!("goose-light")),
    ("Kimi Code", logo!("kimi-dark"), logo!("kimi-light")),
];

fn logo(agent: &str, dark: bool) -> Option<Arc<Image>> {
    type Pair = [Arc<Image>; 2];
    static MADE: LazyLock<HashMap<&str, Pair>> = LazyLock::new(|| {
        let made = |png: &[u8]| Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()));
        LOGOS.iter().map(|(name, dark, light)| (*name, [made(light), made(dark)])).collect()
    });
    MADE.get(agent).map(|pair| pair[usize::from(dark)].clone())
}

/// The letters for an agent and which of the terminal's colours they have.
fn letters(agent: &str) -> (String, usize) {
    match KNOWN.iter().find(|(name, ..)| *name == agent) {
        Some((_, letters, colour)) => ((*letters).to_owned(), *colour),
        None => (agent.chars().take(1).flat_map(char::to_uppercase).collect(), 10),
    }
}

/// `None` is a terminal without an agent.
pub fn badge(terminal: &str, agent: Option<&str>, cx: &App) -> Stateful<gpui::Div> {
    let badge = badge_alone(terminal, agent, cx);
    match agent {
        Some(agent) => badge.tooltip(tip(agent.to_owned())),
        None => badge,
    }
}

/// The same where pointing at it says more than its name.
pub fn badge_alone(terminal: &str, agent: Option<&str>, cx: &App) -> Stateful<gpui::Div> {
    const SIZE: f32 = 18.;
    let t = theme(cx);
    let place = div().id(SharedString::from(format!("agent {terminal}"))).size(u(SIZE)).flex_none().flex();
    let place = place.items_center().justify_center();
    let Some(agent) = agent else { return place.child(icon("terminal", 15., c(t.muted))) };
    let place = place.debug_selector(|| format!("agent {agent}"));
    let own = cx.try_global::<AgentIcons>().and_then(|icons| icons.0.get(agent)).cloned();
    if let Some(own) = own.or_else(|| logo(agent, t.dark)) {
        return place.child(img(own).size(u(SIZE - 1.)));
    }
    let (letters, colour) = letters(agent);
    let colour = c(t.ansi[colour]);
    // No box around them: beside an icon with nothing behind it one looks like a button.
    place.text_color(colour).text_size(u(12.)).line_height(u(SIZE)).font_weight(FontWeight::BOLD).child(letters)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_logo_is_a_small_picture_of_a_known_agent() {
        for (name, dark, light) in LOGOS {
            assert!(KNOWN.iter().any(|(known, ..)| *known == name), "{name}");
            for png in [dark, light] {
                assert_eq!(png[..8], *b"\x89PNG\r\n\x1a\n", "{name}");
                assert_eq!(png[16..24], [0, 0, 0, 64, 0, 0, 0, 64], "{name}");
            }
            assert!(logo(name, true).is_some() && logo(name, false).is_some());
        }
        assert!(logo("some tool", true).is_none());
        // Letters are for an agent that somebody added. Claude Code's own program has its icon.
        let without = KNOWN.iter().filter(|(name, ..)| logo(name, true).is_none());
        assert_eq!(without.map(|(name, ..)| *name).collect::<Vec<_>>(), ["Claude Code"]);
    }

    #[test]
    fn no_two_agents_look_the_same() {
        let drawn = KNOWN.map(|(name, ..)| letters(name));
        let signs: HashSet<_> = drawn.iter().map(|(letters, _)| letters.to_lowercase()).collect();
        let colours: HashSet<_> = drawn.iter().map(|(_, colour)| colour).collect();
        assert_eq!((signs.len(), colours.len()), (KNOWN.len(), KNOWN.len()));
        for tool in Provider::ALL {
            assert!(KNOWN.iter().any(|(name, ..)| *name == tool.name()), "{}", tool.name());
        }
        assert_eq!(letters("some tool").0, "S");
    }
}
