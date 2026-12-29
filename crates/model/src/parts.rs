//! What the panel of a mod shows: a tree of known parts. The mod says it, this checks it, and
//! the app draws it.
use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::pictures::{Bars, Measure, Ring};
use crate::search;
use crate::text::printable;

/// The most parts one panel has, and how deep they lie in each other.
pub const MOST_PARTS: usize = 3000;
const DEEPEST: usize = 40;
const LONGEST: usize = 8000;
/// So many names that this Weavr does not know are told to the author, each with so many signs.
const MOST_UNKNOWN: usize = 20;
const LONGEST_UNKNOWN: usize = 40;
/// The largest value of a picture. Up to here every whole number is written as it is.
const MOST_VALUE: f64 = 1e15;

/// The icons a mod can use. The signs that protect a person are not among them: the eye of a
/// shared terminal, the browser that is connected, and the window's own buttons.
pub const ICONS: &[&str] = &[
    "close",
    "split",
    "plus",
    "find",
    "settings",
    "right",
    "down",
    "up",
    "column",
    "folder",
    "people",
    "question",
    "pin",
    "back",
    "terminal",
    "menu",
    "pull-request",
    "draft",
    "merged",
    "branch",
    "check",
    "cross",
    "clock",
    "comment",
    "tag",
    "bolt",
    "filter",
    "play",
    "pause",
    "bell",
    "bin",
];

/// By what it is for, so that a panel fits every design; or as it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    Text,
    Muted,
    Accent,
    Working,
    Warning,
    Danger,
    Border,
    Line,
    Screen,
    Base,
    Raised,
    Select,
    Chosen,
    OnFill,
    Written(u32),
}

impl Colour {
    pub fn read(name: &str) -> Option<Colour> {
        Some(match name {
            "text" => Colour::Text,
            "muted" => Colour::Muted,
            "accent" => Colour::Accent,
            "working" => Colour::Working,
            "warning" => Colour::Warning,
            "danger" => Colour::Danger,
            "border" => Colour::Border,
            "line" => Colour::Line,
            "screen" => Colour::Screen,
            "base" => Colour::Base,
            "raised" => Colour::Raised,
            "select" => Colour::Select,
            "chosen" => Colour::Chosen,
            "on-fill" => Colour::OnFill,
            written => Colour::Written(hex(written)?),
        })
    }
}

/// `#rrggbb`
pub fn hex(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    u32::from_str_radix(digits, 16).ok()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Spread {
    #[default]
    Start,
    Middle,
    End,
    Between,
}

/// Several parts below or beside each other.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Group {
    pub of: Vec<Part>,
    pub down: bool,
    pub scroll: bool,
    pub wrap: bool,
    /// It takes the room that is left.
    pub grow: bool,
    pub gap: f32,
    pub pad: f32,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub align: Align,
    pub spread: Spread,
    pub back: Option<Colour>,
    pub border: Option<Colour>,
    pub radius: f32,
    /// The number the script knows its answer to a press by.
    pub press: Option<u32>,
    pub tip: Option<String>,
    /// What the other mouse button offers for it (`mods-4`, 3.3).
    pub menu: Vec<Row>,
    /// What is in it can be put in another order (`mods-5`, 3.3). Only a column of several has it.
    pub order: Option<u32>,
}

/// One row of the menu of a part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub title: String,
    pub danger: bool,
    /// Without one it is seen and cannot be chosen.
    pub press: Option<u32>,
}

impl Row {
    pub const MOST: usize = 20;
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Text {
    pub text: String,
    pub size: Option<f32>,
    pub colour: Option<Colour>,
    pub bold: bool,
    pub mono: bool,
    /// One line, cut where the room ends.
    pub cut: bool,
    pub grow: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Button {
    pub text: String,
    pub main: bool,
    pub danger: bool,
    pub off: bool,
    pub press: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Icon {
    pub name: String,
    pub size: f32,
    pub colour: Option<Colour>,
    /// What a screen reader says, and what stands beside the pointer.
    pub label: Option<String>,
    pub press: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bar {
    /// From 0 to 1.
    pub value: f32,
    pub colour: Option<Colour>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Field {
    /// The same field from one view to the next.
    pub id: String,
    pub label: String,
    pub hint: String,
    /// What is in it when it is new.
    pub value: String,
    /// A long text is shown in several rows. It is one line all the same.
    pub wrap: bool,
    pub change: Option<u32>,
    pub enter: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Switch {
    pub label: String,
    pub on: bool,
    pub press: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choosable {
    pub id: String,
    pub title: String,
    /// What stands above it and the others with the same one; empty for none.
    pub group: String,
    pub about: String,
    /// As of [`Part::Sign`].
    pub state: Option<String>,
    pub colour: Option<Colour>,
}

/// One of several, or `many` of them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choice {
    /// The same choice from one view to the next.
    pub id: String,
    pub label: String,
    /// The id of the one that is chosen, where it is one.
    pub value: String,
    pub many: bool,
    /// The ids of those that are chosen, where it is `many`: each is a choice, in their order.
    pub ticked: Vec<String>,
    pub choices: Vec<Choosable>,
    pub change: Option<u32>,
}

impl Choice {
    pub const MOST: usize = 200;

    /// What the chosen one is called; `None` if it is not among them.
    pub fn title(&self) -> Option<&str> {
        self.choices.iter().find(|one| one.id == self.value).map(|one| one.title.as_str())
    }

    /// Those that are chosen, whether it is one or `many`.
    pub fn chosen(&self) -> Vec<&Choosable> {
        let is = |one: &&Choosable| if self.many { self.ticked.contains(&one.id) } else { one.id == self.value };
        self.choices.iter().filter(is).collect()
    }

    /// Those that fit what was typed, best first. A group stays together, behind what is in none.
    pub fn fitting(&self, typed: &str) -> Vec<&Choosable> {
        // The title counts more than what else is said about it.
        let all = |one: &Choosable| search::score(typed, &format!("{} {} {}", one.title, one.about, one.group), "");
        let score = |one: &Choosable| search::score(typed, &one.title, "").or_else(|| Some(all(one)? + 3));
        let mut found: Vec<_> = self.choices.iter().filter_map(|one| Some((score(one)?, one))).collect();
        found.sort_by_key(|(score, _)| *score);
        let mut groups = vec![""];
        for (_, one) in &found {
            if !groups.contains(&one.group.as_str()) {
                groups.push(&one.group);
            }
        }
        found.sort_by_key(|(_, one)| groups.iter().position(|group| *group == one.group));
        found.into_iter().map(|(_, one)| one).collect()
    }
}

/// What a person has ticked in an open list since the mod answered last. A tick builds on the one
/// before it, also while that is still on its way to the mod.
#[derive(Debug, Default)]
pub struct Ticks {
    /// What was chosen, from tick to tick; the last one is what the person sees.
    way: Vec<Vec<String>>,
}

impl Ticks {
    /// What is chosen, where the mod says `is`. That counts, unless it is only behind.
    pub fn now(&self, is: &[String]) -> Vec<String> {
        match self.way.split_last() {
            Some((last, before)) if before.iter().any(|one| one == is) => last.clone(),
            _ => is.to_vec(),
        }
    }

    /// One more tick, or one that is taken away; what the mod is told then.
    pub fn tick(&mut self, choice: &Choice, is: &[String], id: &str) -> Vec<String> {
        let now = self.now(is);
        let there = |one: &str| now.iter().any(|id| id == one);
        let ids = choice.choices.iter().map(|one| one.id.as_str());
        let next: Vec<_> = ids.filter(|one| there(one) != (*one == id)).map(str::to_owned).collect();
        if !self.way.iter().any(|one| one == is) {
            self.way = vec![is.to_vec()];
        }
        self.way.push(next.clone());
        next
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Group(Box<Group>),
    Text(Text),
    Button(Button),
    Icon(Icon),
    /// The sign of what an agent does, by the state's name.
    Sign(String),
    Bar(Bar),
    Badge(Text),
    Field(Field),
    Switch(Switch),
    Choice(Choice),
    Ring(Ring),
    Bars(Bars),
    Line,
    Space,
}

/// Reads a whole view; the error is for the author of the mod. What a later Weavr may draw and this
/// one does not know is left out and named in `unknown`, so that a mod for that one goes on here.
pub fn read(view: &Value, unknown: &mut BTreeSet<String>) -> Result<Part, String> {
    let mut reading = Reading { count: 0, choices: BTreeSet::new(), unknown };
    Ok(reading.part(view, 0)?.unwrap_or_else(|| Part::Group(Box::default())))
}

struct Reading<'a> {
    count: usize,
    /// The ids of the choices: a list that opens belongs to one of them.
    choices: BTreeSet<String>,
    unknown: &'a mut BTreeSet<String>,
}

struct Props<'a>(&'a Map<String, Value>);

impl Props<'_> {
    fn words(&self, name: &str) -> String {
        match self.0.get(name) {
            Some(Value::String(text)) => tidy(text),
            Some(Value::Number(number)) => number.to_string(),
            _ => String::new(),
        }
    }

    fn some_words(&self, name: &str) -> Option<String> {
        Some(self.words(name)).filter(|words| !words.is_empty())
    }

    fn on(&self, name: &str) -> bool {
        self.0.get(name).and_then(Value::as_bool).unwrap_or_default()
    }

    fn number(&self, name: &str, least: f32, most: f32) -> Option<f32> {
        let number = self.0.get(name)?.as_f64()? as f32;
        number.is_finite().then(|| number.clamp(least, most))
    }

    fn does(&self, name: &str) -> Option<u32> {
        self.0.get(name)?.as_u64().and_then(|n| u32::try_from(n).ok())
    }

    fn colour(&self, name: &str) -> Result<Option<Colour>, String> {
        let Some(Value::String(said)) = self.0.get(name) else { return Ok(None) };
        Colour::read(said).map(Some).ok_or_else(|| format!("`{said}` is not a colour"))
    }

    /// The objects in a list; `condition && object` is nothing where the condition does not hold.
    fn list(&self, name: &str, most: usize) -> Result<Vec<Props<'_>>, String> {
        let all = self.0.get(name).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        let all: Vec<_> = all.iter().filter_map(Value::as_object).map(Props).collect();
        if all.len() > most { Err(format!("{name}: more than {most}")) } else { Ok(all) }
    }

    fn one_of<T: Copy + Default>(&self, name: &str, known: &[(&str, T)]) -> Result<T, String> {
        let Some(Value::String(said)) = self.0.get(name) else { return Ok(T::default()) };
        known.iter().find(|(n, _)| n == said).map(|(_, v)| *v).ok_or_else(|| format!("{name}: `{said}` is not known"))
    }
}

fn tidy(text: &str) -> String {
    let mut text = printable(text);
    if text.len() > LONGEST {
        let end = (0..=LONGEST).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
        text.truncate(end);
    }
    text
}

/// Those with an id, each once.
fn choices(all: Vec<Props>) -> Result<Vec<Choosable>, String> {
    let mut there = BTreeSet::new();
    let mut choices = Vec::new();
    for p in all {
        let Some(id) = p.some_words("id").filter(|id| there.insert(id.clone())) else { continue };
        choices.push(Choosable {
            title: p.some_words("title").unwrap_or_else(|| id.clone()),
            id,
            group: p.words("group"),
            about: p.words("about"),
            state: p.some_words("state"),
            colour: p.colour("colour")?,
        });
    }
    Ok(choices)
}

/// Which of these are in `value`: a list of ids, or one alone.
fn ticked(value: Option<&Value>, choices: &[Choosable]) -> Vec<String> {
    let said = value.map_or(&[][..], |value| value.as_array().map_or(std::slice::from_ref(value), Vec::as_slice));
    let id = |one: &Value| match one {
        Value::String(text) => Some(tidy(text)),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    };
    let said: BTreeSet<_> = said.iter().filter_map(id).collect();
    choices.iter().filter(|one| said.contains(&one.id)).map(|one| one.id.clone()).collect()
}

/// Those that say something. They are not counted as parts: nothing of them is drawn with the panel.
fn rows(all: Vec<Props>) -> Vec<Row> {
    let one = |p: Props| {
        let press = p.does("press").filter(|_| !p.on("off"));
        Some(Row { title: p.some_words("title")?, danger: p.on("danger"), press })
    };
    all.into_iter().filter_map(one).collect()
}

impl Reading<'_> {
    fn count(&mut self, more: usize) -> Result<(), String> {
        self.count += more;
        if self.count > MOST_PARTS { Err(format!("more than {MOST_PARTS} parts in one view")) } else { Ok(()) }
    }

    fn unknown(&mut self, name: &str, what: &str) {
        if self.unknown.len() < MOST_UNKNOWN {
            let name: String = tidy(name).chars().take(LONGEST_UNKNOWN).collect();
            self.unknown.insert(format!("`{name}` {what}"));
        }
    }

    /// Each of them is drawn, so each one counts.
    fn measures(&mut self, all: Vec<Props>) -> Result<Vec<Measure>, String> {
        self.count(all.len())?;
        let value = |p: &Props| p.0.get("value").and_then(Value::as_f64).unwrap_or_default().clamp(0., MOST_VALUE);
        all.iter().map(|p| Ok(Measure { value: value(p), label: p.words("label"), colour: p.colour("colour")? })).collect()
    }

    fn part(&mut self, value: &Value, depth: usize) -> Result<Option<Part>, String> {
        self.count(1)?;
        if depth > DEEPEST {
            return Err(format!("parts lie more than {DEEPEST} deep in each other"));
        }
        let map = match value {
            // `condition && part` draws nothing where the condition does not hold.
            Value::Null | Value::Bool(_) => return Ok(None),
            Value::String(text) => return Ok(Some(Part::Text(Text { text: tidy(text), ..Text::default() }))),
            Value::Number(number) => return Ok(Some(Part::Text(Text { text: number.to_string(), ..Text::default() }))),
            Value::Array(_) => return Err("a list stands where one part is expected".to_owned()),
            Value::Object(map) => map,
        };
        let p = Props(map);
        let Some(Value::String(is)) = map.get("is") else {
            return Err("a part has no `is`; use the functions of `ui`".to_owned());
        };
        let text = |p: &Props| -> Result<Text, String> {
            Ok(Text {
                text: p.words("text"),
                size: p.number("size", 9., 48.),
                colour: p.colour("colour")?,
                bold: p.words("weight") == "bold",
                mono: p.on("mono"),
                cut: p.on("cut"),
                grow: p.on("grow"),
            })
        };
        Ok(Some(match is.as_str() {
            "column" | "row" | "scroll" => {
                let mut of = Vec::new();
                if let Some(Value::Array(parts)) = map.get("of") {
                    for inner in parts {
                        of.extend(self.part(inner, depth + 1)?);
                    }
                }
                let order = p.does("order").filter(|_| is == "column" && of.len() > 1);
                let align =
                    [("stretch", Align::Stretch), ("start", Align::Start), ("middle", Align::Middle), ("end", Align::End)];
                let spread =
                    [("start", Spread::Start), ("middle", Spread::Middle), ("end", Spread::End), ("between", Spread::Between)];
                Part::Group(Box::new(Group {
                    of,
                    down: is != "row",
                    scroll: is == "scroll",
                    wrap: p.on("wrap"),
                    grow: p.on("grow") || is == "scroll",
                    gap: p.number("gap", 0., 200.).unwrap_or(0.),
                    pad: p.number("pad", 0., 200.).unwrap_or(0.),
                    width: p.number("width", 0., 2000.),
                    height: p.number("height", 0., 2000.),
                    align: p.one_of("align", &align)?,
                    spread: p.one_of("spread", &spread)?,
                    back: p.colour("back")?,
                    border: p.colour("border")?,
                    radius: p.number("radius", 0., 40.).unwrap_or(0.),
                    press: p.does("press"),
                    tip: p.some_words("tip"),
                    menu: rows(p.list("menu", Row::MOST)?),
                    order,
                }))
            }
            "text" => Part::Text(text(&p)?),
            "badge" => Part::Badge(text(&p)?),
            "button" => Part::Button(Button {
                text: p.words("text"),
                main: p.on("main"),
                danger: p.on("danger"),
                off: p.on("off"),
                press: p.does("press"),
            }),
            "icon" if !ICONS.contains(&p.words("name").as_str()) => {
                self.unknown(&p.words("name"), &format!("is not an icon that this Weavr knows; there are: {}", ICONS.join(", ")));
                return Ok(None);
            }
            "icon" => Part::Icon(Icon {
                name: p.words("name"),
                size: p.number("size", 8., 64.).unwrap_or(16.),
                colour: p.colour("colour")?,
                label: p.some_words("label"),
                press: p.does("press"),
            }),
            "sign" => Part::Sign(p.words("state")),
            "bar" => Part::Bar(Bar { value: p.number("value", 0., 1.).unwrap_or(0.), colour: p.colour("colour")? }),
            "field" => Part::Field(Field {
                id: p.words("id"),
                label: p.words("label"),
                hint: p.words("hint"),
                value: p.words("value"),
                wrap: p.on("wrap"),
                change: p.does("change"),
                enter: p.does("enter"),
            }),
            "switch" => Part::Switch(Switch { label: p.words("label"), on: p.on("on"), press: p.does("press") }),
            "choice" if !self.choices.insert(p.words("id")) => {
                return Err(format!("two choices with the id `{}`", p.words("id")));
            }
            "choice" => {
                let (many, choices) = (p.on("many"), choices(p.list("choices", Choice::MOST)?)?);
                Part::Choice(Choice {
                    id: p.words("id"),
                    label: p.words("label"),
                    value: if many { String::new() } else { p.words("value") },
                    many,
                    ticked: if many { ticked(map.get("value"), &choices) } else { Vec::new() },
                    choices,
                    change: p.does("change"),
                })
            }
            "ring" => Part::Ring(Ring {
                parts: self.measures(p.list("parts", Ring::MOST)?)?,
                size: p.number("size", 40., 200.).unwrap_or(72.),
                text: p.words("text"),
            }),
            "bars" => Part::Bars(Bars {
                bars: self.measures(p.list("bars", Bars::MOST)?)?,
                height: p.number("height", 16., 200.).unwrap_or(48.),
            }),
            "line" => Part::Line,
            "space" => Part::Space,
            other => {
                self.unknown(other, "is not a part that this Weavr knows");
                return Ok(None);
            }
        }))
    }
}
