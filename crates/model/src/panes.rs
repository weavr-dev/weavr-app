//! Reading a project's saved layout, which the terminal interface uses too. Areas are in pixels.
use weavr_types::{Alias, Layout, PaneId, PaneNode, Rect, SplitDir, SplitHandle, Tab, pane_rects, split_border_at};

fn leaves<'a>(node: &'a PaneNode, out: &mut Vec<(PaneId, Option<&'a str>)>) {
    match node {
        PaneNode::Leaf { pane, session } => out.push((*pane, session.as_ref().map(|s| s.as_str()))),
        PaneNode::Split { first, second, .. } => {
            leaves(first, out);
            leaves(second, out);
        }
    }
}

/// The panes of a tab with the terminals in them.
pub fn panes(tab: &Tab) -> Vec<(PaneId, Option<&str>)> {
    let mut out = Vec::new();
    leaves(&tab.root, &mut out);
    out
}

pub fn terminals_in(tab: &Tab) -> Vec<String> {
    panes(tab).into_iter().filter_map(|(_, id)| id.map(str::to_owned)).collect()
}

/// The tab, from 0, and the pane that show a terminal.
pub fn tab_of(layout: &weavr_types::Layout, id: &str) -> Option<(usize, PaneId)> {
    layout.tabs.iter().enumerate().find_map(|(i, tab)| {
        let pane = panes(tab).into_iter().find(|(_, t)| *t == Some(id))?.0;
        Some((i, pane))
    })
}

/// The terminal in a pane.
pub fn terminal_at(layout: &weavr_types::Layout, pane: PaneId) -> Option<String> {
    let (_, id) = layout.tabs.iter().flat_map(panes).find(|(p, _)| *p == pane)?;
    id.map(str::to_owned)
}

/// The terminal in the focused pane.
pub fn focused(tab: &Tab) -> Option<&str> {
    panes(tab).into_iter().find(|(p, _)| *p == tab.focus)?.1
}

/// What a tab is called: its title, else its terminal with the focus or its first one, else its
/// number. The terminal interface has the same rule, and the two below.
pub fn shown_name(tab: &Tab, name: impl Fn(&str) -> Option<String>) -> String {
    let first = || panes(tab).into_iter().find_map(|(_, id)| id);
    let by_terminal = || focused(tab).or_else(first).and_then(&name);
    tab.title.clone().or_else(by_terminal).unwrap_or_else(|| tab.name.clone())
}

/// Teammates know a terminal by its own name, so a tab's new title names the terminal in it as
/// well; of several, those whose name nobody chose. `alias` knows the running ones. Returns the
/// terminals to rename, with their new names.
pub fn names_after_tab(tab: &Tab, title: &str, alias: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    let Some(name) = Alias::from_text(title) else { return Vec::new() };
    let running: Vec<(String, String)> = terminals_in(tab).into_iter().filter_map(|id| Some((alias(&id)?, id))).collect();
    let shell = weavr_types::default_name();
    let before = tab.title.as_deref().and_then(Alias::from_text);
    let follows = |alias: &str| {
        let alias = Alias::new(alias).ok();
        alias.is_some_and(|a| a.is_numbered(&shell) || before.as_ref().is_some_and(|b| a.is_numbered(b)))
    };
    let alone = running.len() == 1;
    let (renamed, kept): (Vec<_>, Vec<_>) = running.into_iter().partition(|(alias, _)| alone || follows(alias));
    let mut taken: Vec<String> = kept.into_iter().map(|(alias, _)| alias).collect();
    let mut out = Vec::new();
    for (alias, id) in renamed {
        let new = name.free(|n| taken.iter().any(|t| t == n)).to_string();
        taken.push(new.clone());
        if new != alias {
            out.push((id, new));
        }
    }
    out
}

/// The name for a terminal started in this tab: the tab's, when it has a title.
pub fn name_in_tab(tab: &Tab, alias: impl Fn(&str) -> Option<String>) -> Option<String> {
    let name = Alias::from_text(tab.title.as_deref()?)?;
    let there: Vec<String> = terminals_in(tab).iter().filter_map(|id| alias(id)).collect();
    Some(name.free(|n| there.iter().any(|t| t == n)).to_string())
}

/// How a tab is divided, whatever runs in it.
pub fn divided(tab: &Tab) -> PaneNode {
    fn walk(node: &PaneNode) -> PaneNode {
        match node {
            PaneNode::Leaf { pane, .. } => PaneNode::Leaf { pane: *pane, session: None },
            PaneNode::Split { dir, ratio_permille, first, second } => PaneNode::Split {
                dir: *dir,
                ratio_permille: *ratio_permille,
                first: Box::new(walk(first)),
                second: Box::new(walk(second)),
            },
        }
    }
    walk(&tab.root)
}

/// Whether the tabs and their panes stand in the same places in the same sizes, whatever runs in
/// them and whichever is in front.
pub fn stand_alike(a: &Layout, b: &Layout) -> bool {
    a.tabs.iter().map(divided).eq(b.tabs.iter().map(divided))
}

/// The split of the line at this place in `borders`. Where another line meets it, the layout names
/// the split of that one: so the first point is taken at which it names this.
pub fn split_of(tab: &Tab, area: Rect, place: usize) -> Option<SplitHandle> {
    let (dir, line) = *borders(tab, area).get(place)?;
    let (points, end) = match dir {
        SplitDir::SideBySide => (line.height, line.x),
        SplitDir::Stacked => (line.width, line.y),
    };
    (0..points).find_map(|along| {
        let (x, y) = if dir == SplitDir::SideBySide { (line.x, line.y + along) } else { (line.x + along, line.y) };
        split_border_at(tab, area, x, y).filter(|split| split.dir() == dir && split.first_end() == end)
    })
}

/// Where each pane is, with a line of one pixel between neighbours.
pub fn places(tab: &Tab, area: Rect) -> Vec<(PaneId, Rect)> {
    let shrink = |(pane, mut r): (PaneId, Rect)| {
        if r.x + r.width < area.x + area.width {
            r.width = r.width.saturating_sub(1);
        }
        if r.y + r.height < area.y + area.height {
            r.height = r.height.saturating_sub(1);
        }
        (pane, r)
    };
    pane_rects(tab, area).into_iter().map(shrink).collect()
}

/// The lines between the panes of a tab, one pixel wide.
pub fn borders(tab: &Tab, area: Rect) -> Vec<(SplitDir, Rect)> {
    fn walk(node: &PaneNode, area: Rect, out: &mut Vec<(SplitDir, Rect)>) {
        let PaneNode::Split { dir, ratio_permille, first, second } = node else { return };
        // As the layout itself divides an area.
        let share = |total: u16| u16::try_from(u32::from(total) * u32::from(*ratio_permille) / 1000).unwrap_or(total);
        let (mut a, mut b, mut line) = (area, area, area);
        match dir {
            SplitDir::SideBySide => {
                a.width = share(area.width);
                (b.x, b.width) = (area.x + a.width, area.width - a.width);
                (line.x, line.width) = (b.x.saturating_sub(1), 1);
            }
            SplitDir::Stacked => {
                a.height = share(area.height);
                (b.y, b.height) = (area.y + a.height, area.height - a.height);
                (line.y, line.height) = (b.y.saturating_sub(1), 1);
            }
        }
        out.push((*dir, line));
        walk(first, a, out);
        walk(second, b, out);
    }
    let mut out = Vec::new();
    walk(&tab.root, area, &mut out);
    out
}
