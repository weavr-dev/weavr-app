//! What teammates share with this person: in the column, one click from a question, and told
//! once when it is new. Only with an account; local work asks no server (WR-PRD-01).
use std::time::Duration;

use gpui::{ClickEvent, Context, Role, SharedString, Stateful, Window, div, prelude::*};
use weavr_app_model::asked::Asked;
use weavr_app_model::settings::Strip;
use weavr_app_model::team::{Theirs, called, theirs};
use weavr_app_model::text::printable;
use weavr_client::{Request, Response};

use super::column::tree_row;
use super::keyboard::Offer;
use super::parts::{cut, icon, icon_button, small, tip};
use super::shell::{FAILURE_SHOWN, Shell, in_front};
use super::strip::{CORNER, Little, little_heading, little_row};
use super::style::{c, t, tf, theme, u};

/// How often it is asked while the window can be seen; hidden, a sixth as often.
pub const SHARES_EVERY: Duration = Duration::from_secs(5);
const HIDDEN: u32 = 6;
/// The group's name among the folded projects; no folder is called so.
pub const GROUP: &str = "team shares";

impl Shell {
    /// What a teammate's terminal is called, so that two of one name are told apart.
    pub fn name_of_theirs(&self, share: &Theirs) -> String {
        called(self.their_shares(), &share.owner, &share.name, &share.id)
    }

    pub fn name_of_asked(&self, a: &Asked) -> String {
        called(self.their_shares(), &a.owner, &a.terminal, &a.session)
    }

    /// `@elif/payments`, as the terminal interface calls it.
    pub fn target(&self, share: &Theirs) -> String {
        format!("@{}/{}", share.owner, self.name_of_theirs(share))
    }

    /// Looks from time to time for as long as the window is there.
    pub fn follow_team_shares(window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mut turn = 0u32;
            loop {
                cx.background_executor().timer(SHARES_EVERY).await;
                turn = turn.wrapping_add(1);
                let asked = this.update_in(cx, |this, window, cx| {
                    if window.is_visible() || turn.is_multiple_of(HIDDEN) {
                        this.look_at_team_shares(window, cx);
                        this.look_at_members(window, cx);
                    }
                });
                if asked.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Asks what teammates share, one question at a time. A refusal changes nothing: the
    /// column's foot says how the connection is.
    pub fn look_at_team_shares(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.logged_in() {
            self.desk.theirs = None;
            return;
        }
        if std::mem::replace(&mut self.desk.asking_theirs, true) {
            return;
        }
        let whose = self.whose();
        let reply = self.link.ask(Request::TeamSessions);
        cx.spawn_in(window, async move |this, cx| {
            let reply = reply.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.desk.asking_theirs = false;
                if let Ok(Ok(Response::Json { value })) = reply
                    && this.logged_in()
                    && this.whose() == whose
                {
                    this.on_team_shares(theirs(&value), window, cx);
                }
            });
        })
        .detach();
    }

    pub fn on_team_shares(&mut self, list: Vec<Theirs>, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.theirs.as_ref() == Some(&list) {
            return;
        }
        // How things were at the start is no news.
        if let Some(before) = &self.desk.theirs {
            let new = list.iter().filter(|s| s.is_new(before)).map(|s| s.id.clone());
            self.desk.untold.extend(new.collect::<Vec<_>>());
        }
        self.desk.theirs = Some(list);
        self.tell_team_shares(window, cx);
        super::shell::notify_if_seen(window, cx);
    }

    /// Says what is new, once somebody is there to read it.
    pub fn tell_team_shares(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !in_front(window) || self.desk.untold.is_empty() {
            return;
        }
        let untold = std::mem::take(&mut self.desk.untold);
        let new: Vec<_> = self.their_shares().iter().filter(|s| untold.contains(&s.id)).cloned().collect();
        if !self.settings.messages {
            return;
        }
        match new.as_slice() {
            [] => {}
            // It ends soon, and is opened somewhere else.
            [one] if one.live.is_some() => {
                let text = tf(cx, "told.shared_live", &[("who", &one.owner), ("name", &self.name_of_theirs(one))]);
                self.say_and_offer(text, Offer::Watch(one.id.clone()), FAILURE_SHOWN, cx);
            }
            [one] => {
                let key = if one.may_ask { "told.shared" } else { "told.shared_seen" };
                let text = tf(cx, key, &[("who", &one.owner), ("name", &self.name_of_theirs(one))]);
                self.say(text, one.may_ask.then(|| one.id.clone()), false, cx);
            }
            more => self.say(tf(cx, "told.shared_more", &[("n", &more.len().to_string())]), None, false, cx),
        }
    }

    pub fn their_shares(&self) -> &[Theirs] {
        self.desk.theirs.as_deref().unwrap_or_default()
    }

    /// Opens it in the person's browser, or says why that is not possible. The window goes on: the
    /// server and the owner's computer decide who gets in (`remote-2`).
    pub fn watch_theirs(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(share) = self.their_shares().iter().find(|s| s.id == id).cloned() else { return };
        let (Some(live), Some(account)) = (&share.live, &self.look.account) else { return };
        let (address, login) = (live.address(&account.server), printable(&account.login));
        let named = [("target", self.target(&share)), ("who", share.owner.clone()), ("login", login)];
        let named = named.each_ref().map(|(name, value)| (*name, value.as_str()));
        self.leave_list(cx);
        let Some(address) = address else { return self.say(t(cx, "team.unsafe_address"), None, true, cx) };
        if live.too_old {
            return self.say(tf(cx, "theirs.too_old", &named), None, true, cx);
        }
        cx.open_url(&address);
        // Long enough to be read on the way back, too.
        self.say_for(tf(cx, "theirs.opens", &named), FAILURE_SHOWN, cx);
    }

    /// The sign that opens it, in a row.
    fn watch_button(&self, share: &Theirs, cx: &mut Context<Self>) -> Stateful<gpui::Div> {
        let (id, words) = (share.id.clone(), t(cx, "theirs.watch"));
        let button = icon_button(format!("watch {id}"), "browser", words.clone(), cx).tooltip(tip(words));
        button.debug_selector(|| format!("watch {id}")).on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
            cx.stop_propagation();
            if ev.click_count() < 2 {
                this.watch_theirs(&id, cx);
            }
        }))
    }

    /// Opens the question to it, the terminal itself where only that is shared, or says why neither
    /// can be done.
    pub fn choose_team_share(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(share) = self.their_shares().iter().find(|s| s.id == id).cloned() else { return };
        self.leave_list(cx);
        let whose = self.target(&share);
        if share.can_be_asked() {
            return self.open_ask(share, window, cx);
        }
        if share.live.is_some() {
            return self.watch_theirs(id, cx);
        }
        self.close_overlay(window, cx);
        let why = if share.may_ask { "asked.is_offline" } else { "asked.only_seen" };
        self.say(tf(cx, why, &[("target", &whose)]), None, false, cx);
    }

    pub fn draw_team_group(
        &self,
        count: usize,
        folded: bool,
        chosen: bool,
        strip: Option<Strip>,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let t_ = theme(cx);
        let name = t(cx, "team.shared_with_you");
        let said = format!("{name}, {count}");
        let row = div()
            .id("team-shares")
            .role(Role::TreeItem)
            .debug_selector(|| "team shares".into())
            .aria_label(said.clone())
            .aria_expanded(!folded)
            .when(chosen, |d| d.aria_active_descendant())
            .flex_none()
            .px(u(8.))
            .flex()
            .items_center()
            .gap(u(7.))
            .rounded(u(4.))
            .border_1()
            .border_color(if chosen { c(t_.accent) } else { gpui::transparent_black() })
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            // In the strip a press on it opens the column.
            .when(strip.is_none(), |d| d.on_click(cx.listener(|this, _, window, cx| this.fold(GROUP, window, cx))));
        if let Some(strip) = strip {
            return little_heading(row, strip, icon("people", 14., c(t_.muted)).into_any_element(), name, said);
        }
        row.child(icon(if folded { "right" } else { "down" }, 12., c(t_.muted)))
            .child(cut(name).flex_1().font_weight(gpui::FontWeight::SEMIBOLD))
            .child(small(cx).flex_none().child(count.to_string()))
    }

    /// Somebody else's terminal always says whose it is and where (WR-UI-02).
    pub fn draw_team_share(
        &self,
        share: &Theirs,
        chosen: bool,
        strip: Option<Strip>,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let t_ = theme(cx);
        let whose = self.target(share);
        let (state, device) = (t(cx, share.state), &share.device);
        // The end of a line may be cut off, and then the computer is what tells two apart.
        let twice = self.name_of_theirs(share) != share.name;
        let state = SharedString::from(if twice { format!("{device} · {state}") } else { format!("{state} · {device}") });
        let live = share.live.as_ref().map(|_| t(cx, "theirs.live"));
        let state = live.map_or(state.clone(), |live| format!("{live} · {state}").into());
        let id = share.id.clone();
        let said = format!("{whose}, {state}");
        let row = tree_row(format!("theirs {id}"), false, chosen, cx)
            .debug_selector(|| format!("theirs {id}"))
            .aria_label(said.clone())
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                // The second of a double click would open a second page.
                if ev.click_count() < 2 {
                    this.choose_team_share(&id, window, cx);
                }
            }));
        if let Some(strip) = strip {
            // Never the eye of what is shared: this one belongs to somebody else.
            let people = |size: f32| {
                let people = icon("people", size, c(t_.muted));
                people.debug_selector(|| format!("not own {}", share.id)).into_any_element()
            };
            let (state, other) = if strip == Strip::Names { (Some(people(CORNER)), None) } else { (None, Some(people(CORNER))) };
            let picture = icon("terminal", 15., c(t_.muted)).into_any_element();
            let (name, back) = (share.name.clone().into(), c(t_.base));
            return little_row(
                row,
                strip,
                Little { picture, state, other, name, said, depth: 0, waits: false, low: false, back },
                cx,
            );
        }
        let watch = share.live.is_some().then(|| self.watch_button(share, cx));
        row.child(icon("people", 14., c(t_.muted)))
            .child(div().flex_1().min_w_0().child(cut(whose).line_height(u(18.))).child(small(cx).child(cut(state))))
            .children(watch)
    }
}
