//! What stopped with the service goes on in the workspaces that are not open, too (`adapter-13`):
//! after the open one, one workspace after another. Nothing that the person sees is another one
//! for it, and nothing else about those workspaces changes; what came of all of them is said
//! once, at the end.
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{Context, Window};
use tokio::sync::oneshot::Receiver;
use weavr_client::{Response, WentOn};
use weavr_types::workspace_key;

use super::layouts;
use super::shell::Shell;

/// The contract of a service that can be asked for a workspace without opening it. An earlier one
/// would open it.
pub const UNSEEN: u32 = 9;

/// Until the next workspace, when something started: a computer that has just started is not
/// loaded with every agent at once.
pub const BETWEEN: Duration = Duration::from_secs(1);

/// The other workspaces, each time the service is there.
#[derive(Default)]
pub struct Elsewhere {
    /// Their turn comes when the workspace that is opened has its answer.
    due: bool,
    /// Goes through them. Without it that ends.
    round: Option<gpui::Task<()>>,
    /// What went on or could not and is not said yet, with the folder of its workspace.
    unsaid: Vec<(PathBuf, WentOn)>,
    /// Something started since the last pause.
    started: bool,
}

impl Shell {
    /// The service is there, for the first time or again.
    pub fn others_go_on_next(&mut self) {
        self.elsewhere.due = self.look.contract >= UNSEEN && self.those_not_to_go_on().is_some();
    }

    /// Whatever is left goes on when the service is there the next time.
    pub fn leave_the_others(&mut self, cx: &mut Context<Self>) {
        let unsaid = std::mem::take(&mut self.elsewhere).unsaid;
        self.say_went_on(&unsaid, cx);
    }

    /// Each has a new terminal in the pane it had, or could not go on.
    pub fn on_went_on(&mut self, path: &Path, went_on: Vec<WentOn>, cx: &mut Context<Self>) {
        self.take_over(&went_on, cx);
        self.elsewhere.started |= went_on.iter().any(|one| one.new.is_some());
        // One that was tried twice counts once.
        self.elsewhere.unsaid.retain(|(_, before)| went_on.iter().all(|one| one.old != before.old));
        self.elsewhere.unsaid.extend(went_on.into_iter().map(|one| (path.to_owned(), one)));
    }

    /// The workspace that is opened was answered. If it is their turn, the others follow.
    pub fn go_on_elsewhere(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.elsewhere.round.is_some() {
            return;
        }
        if !std::mem::take(&mut self.elsewhere.due) {
            return self.leave_the_others(cx);
        }
        let mut all = self.look.workspaces.clone();
        all.sort_by_key(|w| std::cmp::Reverse(w.updated_at_ms));
        let all: Vec<PathBuf> = all.into_iter().map(|w| w.path).filter(|path| self.is_elsewhere(path)).collect();
        self.elsewhere.round = Some(cx.spawn_in(window, async move |this, cx| {
            for path in all {
                let started = this.update(cx, |this, _| std::mem::take(&mut this.elsewhere.started));
                if started.unwrap_or(false) {
                    cx.background_executor().timer(BETWEEN).await;
                }
                let Ok(asked) = this.update(cx, |this, _| this.ask_elsewhere(&path)) else { return };
                let Some(asked) = asked else { continue };
                // Without an answer the service has gone.
                let Ok(Ok(reply)) = asked.await else { break };
                let _ = this.update_in(cx, |this, window, cx| {
                    this.learn_other(reply, window, cx);
                    this.link.look_now();
                    cx.notify();
                });
            }
            let _ = this.update(cx, |this, cx| this.leave_the_others(cx));
        }));
    }

    /// On the list, and nobody has opened it: that does the same.
    fn is_elsewhere(&self, path: &Path) -> bool {
        let key = workspace_key(path);
        let opened = self.opening.as_ref() == Some(&key) || self.open.as_ref().is_some_and(|open| open.key == key);
        !opened && self.look.workspaces.iter().any(|w| workspace_key(&w.path) == key)
    }

    /// As it is now: the person may have turned it off meanwhile, or put one away.
    fn ask_elsewhere(&self, path: &Path) -> Option<Receiver<Result<Response, String>>> {
        let away = self.those_not_to_go_on().filter(|_| self.is_elsewhere(path))?;
        Some(self.link.ask(layouts::unseen(path.to_owned(), Some(away))))
    }
}
