//! A pinned tab (`arrange-3`): what the small tab shows, and what can be done with it. Where it
//! stands and that it is not closed are rules of the layout itself.
use unicode_segmentation::UnicodeSegmentation;
use weavr_types::{Layout, Panes};

use crate::keymap::{Command, Side};
use crate::watch::Mark;

/// The first contract with which the service keeps pins. With an older one nothing offers them.
pub const KEEPS_PINS: u32 = 18;

/// How many tabs are pinned: they are the first ones.
pub fn count(layout: &Layout) -> usize {
    layout.tabs.iter().take_while(|tab| tab.pinned).count()
}

// ---- what it shows ----

/// The first two letters of its name, as they are written. Signs count only where there are no
/// letters. Not `names::two_letters`, which makes them from two words.
pub fn letters(name: &str) -> String {
    let first = |of: fn(char) -> bool| name.graphemes(true).filter(|one| one.chars().any(of)).take(2).collect::<String>();
    Some(first(char::is_alphanumeric)).filter(|letters| !letters.is_empty()).unwrap_or_else(|| first(|c| !c.is_whitespace()))
}

/// What the sign in its corner says, the most pressing last. Nothing new has no sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// Its program stopped together with Weavr.
    Left,
    Ended,
    /// Its program ended without a fault.
    Finished,
    Works(Mark),
    /// The agent finished, and nobody has looked yet.
    Done,
    /// With this code.
    Failed(i32),
    Waits,
}

impl State {
    /// Its words in the catalog; those of a failure want the `code`.
    pub fn text(self) -> &'static str {
        match self {
            State::Left => "tree.left",
            State::Ended => "tree.ended",
            State::Finished => "tree.done",
            State::Works(mark) => mark.text(),
            State::Done => Mark::Done.text(),
            State::Failed(_) => "tree.failed",
            State::Waits => Mark::Waiting.text(),
        }
    }
}

/// The most pressing of its terminals. `runs`: the marks of those that run. `ended`: of the others
/// the code, and whether they stopped with Weavr; only a failure counts beside one that runs.
pub fn state(runs: &[Option<Mark>], ended: &[(Option<i32>, bool)]) -> Option<State> {
    let running = runs.iter().flatten().map(|mark| match mark {
        Mark::Waiting => State::Waits,
        Mark::Done => State::Done,
        mark => State::Works(*mark),
    });
    let over = ended.iter().map(|one| match one {
        (_, true) => State::Left,
        (None, _) => State::Ended,
        (Some(0), _) => State::Finished,
        (Some(code), _) => State::Failed(*code),
    });
    running.chain(over.filter(|one| runs.is_empty() || matches!(one, State::Failed(_)))).max()
}

/// Whether its place in the row is said with its name: another tab is called the same.
pub fn says_place(names: &[String], tab: usize) -> bool {
    names.iter().enumerate().any(|(at, name)| at != tab && names.get(tab) == Some(name))
}

// ---- what can be done ----

/// What the command about the pin of a tab does: `true` pins it, `false` takes the pin away.
/// `None`: it is not offered, for the service would lose the pin, or a pane has others beside it.
pub fn turns(layout: &Layout, of: Panes, contract: u32) -> Option<bool> {
    let (Panes::One(pane) | Panes::Tab(pane)) = of;
    let tab = layout.tabs.iter().find(|tab| tab.root.leaf(pane).is_some())?;
    let whole = matches!(of, Panes::Tab(_)) || tab.root.leaves().len() == 1;
    (whole && contract >= KEEPS_PINS).then_some(!tab.pinned)
}

/// Whether this command would take a pinned tab away: then it leaves everything as it is. Its row
/// in a menu cannot be chosen; from elsewhere the person is told. `of`: what the menu is about, or
/// what the keys mean.
pub fn stays(layout: &Layout, command: Command, of: Panes) -> bool {
    matches!(command, Command::CloseTab | Command::ClosePane | Command::ToBackground) && layout.keeps(of)
}

/// Where one step brings a tab. It stays among the pinned ones, or among the others; `None` at the
/// end of its part.
pub fn step(layout: &Layout, tab: usize, side: Side) -> Option<usize> {
    let border = count(layout);
    let part = if tab < border { 0..border } else { border..layout.tabs.len() };
    let to = match side {
        Side::Left | Side::Up => tab.checked_sub(1)?,
        Side::Right | Side::Down => tab + 1,
    };
    part.contains(&to).then_some(to)
}
