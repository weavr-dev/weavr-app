//! How the whole window looks: colours, the column, the room between panes, and which mods stand
//! where (`mods-1`). It is data; what protects the person cannot be designed away.
use serde::Deserialize;
use serde_json::Value;

use crate::mods::{Words, Wrong, check_id, read_format};
use crate::parts::hex;
use crate::places::LEAST_MAIN;
use crate::settings::Look;
use crate::theme::{DARK, LIGHT, Theme, unreadable};

pub use crate::mods::Side;

/// What is left for the terminals above and below panels.
pub const LEAST_HIGH: f32 = 240.;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Column {
    pub width: Option<u16>,
    pub shown: Option<bool>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Panes {
    pub gap: f32,
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// The id of the mod.
    pub of: String,
    pub side: Side,
    pub size: Option<u16>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Design {
    pub id: String,
    pub name: Words,
    pub about: Words,
    pub version: String,
    pub author: String,
    pub look: Option<Look>,
    pub dark: Theme,
    pub light: Theme,
    /// Colours it names that could not be read, by their names.
    pub not_used: Vec<String>,
    /// Of the terminals.
    pub font: Option<String>,
    pub column: Column,
    pub panes: Panes,
    pub panels: Vec<Placed>,
}

impl Default for Design {
    /// The one everybody starts with.
    fn default() -> Design {
        Design {
            id: "weavr".to_owned(),
            name: "Weavr".into(),
            about: Words::default(),
            version: String::new(),
            author: String::new(),
            look: None,
            dark: DARK,
            light: LIGHT,
            not_used: Vec::new(),
            font: None,
            column: Column::default(),
            panes: Panes::default(),
            panels: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    #[serde(rename = "format")]
    _format: u32,
    id: String,
    name: Words,
    #[serde(default)]
    about: Words,
    #[serde(default)]
    version: String,
    #[serde(default)]
    author: String,
    look: Option<Look>,
    #[serde(default)]
    colours: Colours,
    font: Option<String>,
    #[serde(default)]
    column: WrittenColumn,
    #[serde(default)]
    panes: WrittenPanes,
    #[serde(default)]
    panels: Vec<WrittenPanel>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Colours {
    dark: serde_json::Map<String, Value>,
    light: serde_json::Map<String, Value>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct WrittenColumn {
    width: Option<u16>,
    shown: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct WrittenPanes {
    gap: f32,
    radius: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenPanel {
    #[serde(rename = "mod")]
    of: String,
    side: Side,
    size: Option<u32>,
}

fn broken(what: String) -> Wrong {
    Wrong::Broken(what)
}

/// The colours of `base` with those that are named. What cannot be read goes back to `base`.
fn coloured(base: Theme, named: &serde_json::Map<String, Value>, not_used: &mut Vec<String>) -> Result<Theme, Wrong> {
    let one = |name: &str, value: &Value| {
        let colour = value.as_str().and_then(hex);
        colour.ok_or_else(|| broken(format!("colours: `{name}` is not written as #rrggbb")))
    };
    let mut theme = base;
    let mut changed: Vec<&str> = Vec::new();
    for (name, value) in named {
        match (name.as_str(), value) {
            ("ansi", Value::Array(list)) if list.len() == 16 => {
                for (into, value) in theme.ansi.iter_mut().zip(list) {
                    *into = one("ansi", value)?;
                }
            }
            ("ansi", _) => return Err(broken("colours: `ansi` is a list of sixteen".to_owned())),
            _ => {
                let into = theme.colour_mut(name).ok_or_else(|| broken(format!("colours: `{name}` is not known")))?;
                *into = one(name, value)?;
            }
        }
        changed.push(name);
    }
    while let Some((word, back)) = unreadable(&theme).first().copied() {
        // The word goes back first; if it is ours, what is behind it does.
        let Some(at) = changed.iter().position(|n| *n == word).or_else(|| changed.iter().position(|n| *n == back)) else { break };
        let name = changed.remove(at);
        let mut ours = base;
        match (theme.colour_mut(name), ours.colour_mut(name)) {
            (Some(into), Some(from)) => *into = *from,
            _ => theme.ansi = base.ansi,
        }
        not_used.push(name.to_owned());
    }
    Ok(theme)
}

impl Design {
    pub fn read(text: &str) -> Result<Design, Wrong> {
        let w: Written = read_format(text)?;
        check_id("id", &w.id)?;
        let mut not_used = Vec::new();
        let dark = coloured(DARK, &w.colours.dark, &mut not_used)?;
        let light = coloured(LIGHT, &w.colours.light, &mut not_used)?;
        not_used.sort();
        not_used.dedup();
        let mut panels = Vec::new();
        for panel in w.panels {
            check_id("panels", &panel.of)?;
            panels.push(Placed { of: panel.of, side: panel.side, size: panel.size.map(|size| panel.side.within(size)) });
        }
        let within = |v: f32, most: f32| if v.is_finite() { v.clamp(0., most) } else { 0. };
        let short = |text: &str| Words::from(text).trimmed(60).get(crate::text::Lang::En).to_owned();
        Ok(Design {
            name: w.name.trimmed(60),
            about: w.about.trimmed(400),
            version: short(&w.version),
            author: short(&w.author),
            look: w.look,
            dark,
            light,
            not_used,
            font: w.font.map(|font| short(&font)).filter(|font| !font.is_empty()),
            column: Column { width: w.column.width, shown: w.column.shown },
            panes: Panes { gap: within(w.panes.gap, 32.), radius: within(w.panes.radius, 24.) },
            panels,
            id: w.id,
        })
    }
}

/// The size each panel gets in a room of this size, `None` where it has none. The first ones come
/// first, and the terminals keep what they need.
pub fn fit(panels: &[(Side, f32)], width: f32, height: f32) -> Vec<Option<f32>> {
    let (mut wide, mut high) = (width - LEAST_MAIN, height - LEAST_HIGH);
    let one = |(side, size): &(Side, f32)| {
        let left = if side.is_beside() { &mut wide } else { &mut high };
        let size = size.min(*left);
        let fits = *side != Side::Window && size >= f32::from(side.within(0));
        if fits {
            *left -= size;
        }
        fits.then_some(size)
    };
    panels.iter().map(one).collect()
}

/// A part of the room below the title bar, in the lengths of the window.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Room {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The strip with the letters of small panels, at the left or right of the window.
pub const PANEL_STRIP: f32 = 46.;

/// Where such a strip stands at the left and at the right, if one is wanted there and the terminals
/// keep what they need, and the room between them.
pub fn strips(wanted: [bool; 2], width: f32, height: f32) -> ([Option<Room>; 2], Room) {
    let mut left = Room { x: 0., y: 0., width, height };
    let mut one = |at: usize| {
        let fits = wanted[at] && left.width - PANEL_STRIP >= LEAST_MAIN;
        fits.then(|| {
            left.width -= PANEL_STRIP;
            let x = if at == 0 { std::mem::replace(&mut left.x, PANEL_STRIP) } else { left.x + left.width };
            Room { x, y: 0., width: PANEL_STRIP, height }
        })
    };
    let strips = [one(0), one(1)];
    (strips, left)
}

/// Where the panels stand, each taken off a side of what the ones before it left, and the room
/// of the terminals.
pub fn dock(panels: &[(Side, f32)], width: f32, height: f32) -> (Vec<Option<Room>>, Room) {
    let mut left = Room { x: 0., y: 0., width, height };
    let one = |((side, _), size): (&(Side, f32), Option<f32>)| {
        let size = size?;
        let mut room = left;
        if side.is_beside() {
            room.width = size;
            left.width -= size;
        } else {
            room.height = size;
            left.height -= size;
        }
        match side {
            Side::Left => left.x += size,
            Side::Top => left.y += size,
            Side::Right => room.x += left.width,
            Side::Bottom => room.y += left.height,
            Side::Window => {}
        }
        Some(room)
    };
    (panels.iter().zip(fit(panels, width, height)).map(one).collect(), left)
}
