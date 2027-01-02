//! What a new terminal can start, for the window that asks, the page of an empty place and its
//! keys: one list, so that a number means the same in all three (`adapter-15`).
use gpui::{Context, SharedString};
use weavr_app_model::entries::offered;
use weavr_app_model::launch::{Choice, choices, renewed};
use weavr_client::{Request, Response};

use super::agents::{AgentIcons, of_others};
use super::overlay::Overlay;
use super::shell::{Service, Shell};
use super::style::t;

impl Shell {
    pub fn startable(&self) -> Vec<Choice> {
        let all = choices(self.finds, self.other_tools.as_deref().unwrap_or_default(), &self.settings.started);
        match &self.agents.told {
            Some(kept) => offered(all, kept),
            None => all,
        }
    }

    /// Asks the service for the agents that only it knows how to start. Until it answers, those of
    /// its last answer are offered.
    pub fn look_for_others(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.service, Service::Up) {
            return;
        }
        let answer = self.link.ask(Request::AgentTools);
        cx.spawn(async move |this, cx| {
            let found = match answer.await {
                Ok(Ok(Response::AgentTools { others, .. })) => others,
                // A service that does not know the request has none to offer.
                Ok(Ok(_)) => Vec::new(),
                _ => return,
            };
            let (named, looks_on) = (found.clone(), this.read_with(cx, |this, _| this.looks_on));
            let _ = this.update(cx, |this, cx| {
                this.change_startable(|this| this.other_tools = Some(found));
                cx.notify();
            });
            let Ok(looks_on) = looks_on else { return };
            // It reads files, and asks the system where they may be.
            let icons = cx.background_executor().spawn(async move { of_others(&named, &looks_on()) }).await;
            let _ = this.update(cx, |_, cx| {
                cx.default_global::<AgentIcons>().add(icons);
                cx.notify();
            });
        })
        .detach();
    }

    /// The chosen rows stay on the same entry whatever `change` does to the list.
    pub fn change_startable(&mut self, change: impl FnOnce(&mut Self)) {
        let at = |list: &[Choice], id: Option<String>| list.iter().position(|c| Some(&c.id) == id.as_ref()).unwrap_or(0);
        let chosen = self.startable().get(self.empty_at).map(|c| c.id.clone());
        change(self);
        let now = self.startable();
        self.empty_at = at(&now, chosen);
        if let Some(Overlay::New(new)) = &mut self.overlay {
            let chosen = new.choices.get(new.at).map(|c| c.id.clone());
            new.choices = renewed(&new.choices, now);
            new.at = at(&new.choices, chosen);
        }
    }

    /// Whose account an agent uses; that there is none, once that is known.
    pub fn words_about_agents(&self, choices: &[Choice], cx: &gpui::App) -> SharedString {
        match choices.iter().any(|choice| !choice.is_shell()) {
            true => t(cx, "new.account"),
            false if self.other_tools.is_some() => t(cx, "new.no_agent"),
            false => SharedString::default(),
        }
    }
}
