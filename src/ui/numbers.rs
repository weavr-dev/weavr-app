//! The list of open pull requests and issues while somebody writes `#` (`conversation-7`): when
//! GitHub is asked, and what is said when nothing came.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{Context, SharedString, Window};
use weavr_app_model::numbers::{Kind, Open};

use super::shell::Shell;
use super::style::{t, tf};
use super::writing::Item;
use crate::numbers::{Gh, Github, Listed, Why, ask};

/// So long an answer is good enough, and so long nobody asks again after none came.
const GOOD_FOR: Duration = Duration::from_secs(60);
const NOT_AGAIN: Duration = Duration::from_secs(15);

pub struct Numbers {
    github: Arc<dyn Github>,
    /// The account that this is about.
    account: String,
    /// When and for which folders it was asked last.
    asked: Option<(Instant, Vec<PathBuf>)>,
    runs: bool,
    /// An earlier answer stays while the next one is on its way.
    listed: Option<Listed>,
    trouble: Option<Why>,
}

impl Default for Numbers {
    fn default() -> Numbers {
        Numbers::from(Arc::new(Gh))
    }
}

impl Numbers {
    pub fn from(github: Arc<dyn Github>) -> Numbers {
        Numbers { github, account: String::new(), asked: None, runs: false, listed: None, trouble: None }
    }

    /// Nothing for another account: what one sees is not shown to the next.
    pub fn all(&self, account: &str) -> &[Open] {
        self.listed.as_ref().filter(|_| self.account == account).map(|listed| listed.all.as_slice()).unwrap_or_default()
    }

    /// Instead of a list, or below it: what is missing.
    pub fn trouble(&self, cx: &gpui::App) -> Option<SharedString> {
        let key = match self.trouble {
            Some(Why::NoRepository) => "numbers.no_repository",
            Some(Why::NoProgram) => "numbers.no_program",
            Some(Why::NoLogin) => "numbers.no_login",
            Some(Why::NoAnswer) => "numbers.no_answer",
            None => {
                let listed = self.listed.as_ref()?;
                let missing = listed.missing.as_ref()?;
                return Some(tf(cx, "numbers.missing", &[("repository", missing), ("login", &listed.login)]));
            }
        };
        Some(t(cx, key))
    }

    /// Instead of a list.
    pub fn nothing(&self, cx: &gpui::App) -> SharedString {
        let none = if self.listed.is_some() { "numbers.none" } else { "numbers.asking" };
        self.trouble(cx).unwrap_or_else(|| t(cx, none))
    }

    /// With which login GitHub was asked.
    pub fn login(&self, cx: &gpui::App) -> Option<SharedString> {
        self.listed.as_ref().map(|listed| tf(cx, "numbers.as", &[("login", &listed.login)]))
    }
}

pub fn kind_words(kind: Kind, cx: &gpui::App) -> SharedString {
    t(
        cx,
        match kind {
            Kind::PullRequest => "numbers.pull_request",
            Kind::Draft => "numbers.draft",
            Kind::Issue => "numbers.issue",
        },
    )
}

impl Shell {
    /// The folders of the workspaces, the one in front first.
    fn folders_of_projects(&self) -> Vec<PathBuf> {
        let front = self.open.as_ref().map(|open| &open.key);
        let mut projects = self.projects();
        projects.sort_by_key(|p| Some(&p.key) != front);
        projects.into_iter().map(|p| p.folder).collect()
    }

    /// While the list is open. Asks GitHub only if what is known is too old, never for a key.
    pub fn look_at_numbers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((account, login)) = self.me().map(|(account, login)| (account.to_owned(), login.to_owned())) else { return };
        let (now, folders) = (cx.background_executor().now(), self.folders_of_projects());
        let numbers = &mut self.numbers;
        if numbers.account != account {
            numbers.account = account.clone();
            (numbers.asked, numbers.listed, numbers.trouble) = (None, None, None);
            cx.notify();
        }
        let good_for = if numbers.trouble.is_some() { NOT_AGAIN } else { GOOD_FOR };
        let is_good = |(at, of): &(Instant, Vec<PathBuf>)| *of == folders && now.saturating_duration_since(*at) < good_for;
        if numbers.runs || numbers.asked.as_ref().is_some_and(is_good) {
            return;
        }
        (numbers.runs, numbers.asked) = (true, Some((now, folders.clone())));
        let github = numbers.github.clone();
        let answer = cx.background_executor().spawn(async move { ask(github.as_ref(), &login, &folders) });
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.numbers.runs = false;
                // Somebody else is logged in by now: it is not for them.
                if this.numbers.account == account {
                    this.on_numbers(answer, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn on_numbers(&mut self, answer: Result<Listed, Why>, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = |this: &Self| match this.offered(window, cx) {
            Some(offered) => offered.items.into_iter().nth(offered.chosen),
            None => None,
        };
        let before = chosen(self);
        match answer {
            Ok(listed) => (self.numbers.listed, self.numbers.trouble) = (Some(listed), None),
            Err(why) => {
                if why != Why::NoAnswer {
                    self.numbers.listed = None;
                }
                self.numbers.trouble = Some(why);
            }
        }
        // Newer ones stand above it now, and Enter still takes the one that was chosen.
        let Some(Item::Number(before)) = before else { return };
        let is = |item: &Item| matches!(item, Item::Number(open) if open.number == before.number);
        let at = self.offered(window, cx).and_then(|offered| offered.items.iter().position(is));
        if let Some(panel) = self.team_panel() {
            panel.writing.choose(at.unwrap_or(0));
        }
    }
}
