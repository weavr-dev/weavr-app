//! Taking back a move of a pane or a tab (`arrange-2`), or the pinning of one (`arrange-3`): how
//! everything stood before it and after it.
use weavr_types::{Layout, PaneId, PaneNode, Panes, SessionId, Tab};

use crate::panes::stand_alike;

#[derive(Debug, Clone)]
pub struct Moved {
    what: Panes,
    before: Layout,
    after: Layout,
}

fn tab_of(layout: &Layout, pane: PaneId) -> Option<usize> {
    layout.tabs.iter().position(|tab| tab.root.leaf(pane).is_some())
}

fn fill(node: &mut PaneNode, by: &impl Fn(PaneId) -> Option<Option<SessionId>>) {
    match node {
        PaneNode::Leaf { pane, session } => *session = by(*pane).unwrap_or(session.take()),
        PaneNode::Split { first, second, .. } => {
            fill(first, by);
            fill(second, by);
        }
    }
}

impl Moved {
    pub fn new(what: Panes, before: Layout, after: Layout) -> Moved {
        Moved { what, before, after }
    }

    /// Whether tabs, panes and sizes are still as the move left them, and the same tabs pinned: one
    /// that was pinned since is not unpinned by taking back something else.
    pub fn stands(&self, now: &Layout) -> bool {
        let pins = |layout: &Layout| layout.tabs.iter().map(|tab| tab.pinned).collect::<Vec<_>>();
        stand_alike(&self.after, now) && pins(&self.after) == pins(now)
    }

    /// Every pane in its place and size of before, with the pins and the tab in front of then. What
    /// runs in them, and names that were given since, are those of now.
    pub fn taken_back(&self, now: &Layout) -> Layout {
        let mut layout = now.clone();
        layout.tabs = self.before.tabs.clone();
        layout.active_tab = self.before.active_tab;
        for tab in &mut layout.tabs {
            if let Some(title) = self.new_title(tab, now) {
                tab.title = title;
            }
            fill(&mut tab.root, &|pane| now.tabs.iter().find_map(|tab| tab.root.leaf(pane)).map(|session| session.cloned()));
        }
        layout
    }

    /// The title that a tab of before got after the move, if it got another one.
    fn new_title(&self, tab: &Tab, now: &Layout) -> Option<Option<String>> {
        let panes: Vec<PaneId> = tab.root.leaves().into_iter().map(|(pane, _)| pane).collect();
        let went = |pane: &PaneId| match self.what {
            Panes::One(one) => one == *pane,
            Panes::Tab(one) => panes.contains(&one),
        };
        let stayed = panes.iter().find(|pane| !went(pane));
        let at = tab_of(&self.after, *stayed.or(panes.first())?)?;
        let (then, now) = (self.after.tabs.get(at)?, now.tabs.get(at)?);
        // A whole tab that went into another one has the name of that one now.
        let is_it = stayed.is_some() || then.root.leaves().len() == panes.len();
        (is_it && now.title != then.title).then(|| now.title.clone())
    }
}
