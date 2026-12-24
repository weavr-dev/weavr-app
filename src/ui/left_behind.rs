//! The tabs of projects that are not open. The service tells only with them which terminals ended
//! there, and in which order the others are: they are asked for where either is not known.
use std::collections::HashMap;

use gpui::{Context, Window};
use weavr_app_model::panes;
use weavr_app_model::tree::Ended;
use weavr_client::WorkspaceView;
use weavr_types::workspace_key;

use super::going_on::STARTS_AGAIN;
use super::shell::Shell;

/// So many of the projects used last are looked at.
const MOST: usize = 20;

/// For each project the tabs and running terminals it had when it was looked at.
#[derive(Default)]
pub struct LookedAt(HashMap<String, (usize, usize)>);

impl LookedAt {
    pub fn forget(&mut self) {
        self.0.clear();
    }

    fn is_new(&self, key: &str, one: &WorkspaceView) -> bool {
        let before = self.0.get(key);
        let fewer = before.is_some_and(|(_, ran)| one.sessions_running < *ran);
        let ordered = before.is_none() && one.sessions_running > 1;
        before != Some(&(one.tabs, one.sessions_running)) && (one.sessions_running < one.tabs || fewer || ordered)
    }
}

impl Shell {
    /// Asks for the tabs of projects in which something ended or several run. To the service that is using them,
    /// and it lists the one used last first: so all that were used later are asked for as well,
    /// in their order. `opens` is asked for anyway, after these.
    pub fn look_at_the_others(&mut self, opens: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        // An older service would forget what ended there.
        if self.look.contract < STARTS_AGAIN {
            return;
        }
        let mut all: Vec<_> = self.look.workspaces.iter().map(|w| (workspace_key(&w.path), w.clone())).collect();
        all.sort_by_key(|(_, w)| std::cmp::Reverse(w.updated_at_ms));
        all.truncate(MOST);
        all.reverse();
        let open = self.open.as_ref().map(|open| open.key.clone());
        let own = |key: &str| Some(key) == opens || Some(key) == open.as_deref();
        let first = all.iter().position(|(key, one)| !own(key) && self.looked_at.is_new(key, one));
        for (key, one) in &all {
            self.looked_at.0.insert(key.clone(), (one.tabs, one.sessions_running));
        }
        for (key, one) in all.into_iter().skip(first.unwrap_or(usize::MAX)) {
            if Some(&key) == open.as_ref() {
                self.look_at_layout(window, cx);
            } else if Some(key.as_str()) != opens {
                self.load_layout(one.path, None, window, cx, |this, _, window, _| this.refresh(window));
            }
        }
    }

    /// Terminals that ended and still have a tab, in every project that was looked at.
    pub fn ended(&self) -> Vec<Ended> {
        let mut all = self.ended_here();
        for (key, layout) in self.other_layouts() {
            let all_of = |(place, tab)| panes::terminals_in(tab).into_iter().map(move |id| (Some(place), id));
            for (place, id) in layout.tabs.iter().enumerate().flat_map(all_of).filter(|(_, id)| self.has_ended(id)) {
                let Some(known) = self.known.get(&id) else { continue };
                let (name, project, code) = (known.alias.clone(), key.clone(), known.exit_code);
                all.push(Ended {
                    id,
                    name,
                    project,
                    tab: None,
                    place,
                    started_ms: known.started_at_ms,
                    left: known.left,
                    code,
                    pinned_from: None,
                });
            }
        }
        all
    }

    /// Whether some project's tabs still have this terminal.
    pub fn has_a_tab(&self, id: &str) -> bool {
        let here = self.open.as_ref().is_some_and(|open| panes::tab_of(&open.layout, id).is_some());
        here || self.other_layouts().any(|(_, layout)| panes::tab_of(layout, id).is_some())
    }

    /// The folder of the project in whose tabs an ended terminal is.
    pub fn folder_of_ended(&self, id: &str) -> Option<std::path::PathBuf> {
        let ended = self.ended().into_iter().find(|ended| ended.id == id)?;
        self.projects().into_iter().find(|project| project.key == ended.project).map(|project| project.folder)
    }
}
