//! Messages of the team on a paired phone or browser (`conversation-9`): a switch for each, off at
//! first, and what a yes means before it is given. Right after a phone was paired it is asked here
//! once, while the phone is in the hand. It never turns itself on.
use std::cell::Cell;
use std::rc::Rc;

use gpui::{Context, Div, FontWeight, div, prelude::*};
use weavr_app_model::talk::device;
use weavr_client::{PairState, RemoteBrowser, Request};

use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, small, wrap};
use super::settings_view::{note, switch};
use super::shell::Shell;
use super::stops::{Stops, into_sight_if};
use super::style::{c, t, tf, theme, u};

#[derive(Default)]
pub struct PhoneMessages {
    /// The device whose text stands there, and whether it was paired just now.
    asks: Option<(String, bool)>,
    /// That text has just come.
    arrived: Rc<Cell<bool>>,
    /// The last code after which it was asked: once for each.
    asked_after: Option<u64>,
}

impl Shell {
    /// A phone that was paired on this page just now: may it have the messages, too? Not without a
    /// team, whose messages these would be.
    pub fn look_at_pairing(&mut self) {
        let Some(Overlay::Settings(Page::Remote)) = &self.overlay else { return };
        let (Some(remote), Some((_, offer, _))) = (&self.look.remote, &self.code) else { return };
        let PairState::Paired { browser_id, .. } = &remote.pairing else { return };
        let is_new = remote.offer == *offer && self.phone_messages.asked_after != Some(*offer);
        let is_off = |b: &RemoteBrowser| b.id == *browser_id && b.remote_messages == Some(false);
        if is_new && !self.desk.teams().is_empty() && remote.browsers.iter().any(is_off) {
            let (id, offer) = (browser_id.clone(), *offer);
            self.phone_messages.asked_after = Some(offer);
            self.ask_about_messages(id, true);
        }
    }

    /// Lets the text about one device stand there. `paired`: just now.
    pub fn ask_about_messages(&mut self, id: String, paired: bool) {
        self.phone_messages.asks = Some((id, paired));
        self.phone_messages.arrived.set(true);
    }

    /// The page is opened anew, or it is another person's.
    pub fn forget_phone_question(&mut self) {
        self.phone_messages.asks = None;
    }

    /// What a click on this page may have been meant for: whatever stands above a button moves it.
    pub fn phone_messages_shown(&self) -> String {
        let browsers = self.look.remote.iter().flat_map(|r| &r.browsers);
        let browsers: Vec<_> = browsers.map(|b| (&b.id, b.remote_messages)).collect();
        format!("{:?} {browsers:?}", self.phone_messages.asks)
    }

    /// The switch of one device, and below it the text before a yes. None from an older service.
    pub fn draw_phone_messages(&self, browser: &RemoteBrowser, cx: &mut Context<Self>) -> Option<Div> {
        let on = browser.remote_messages?;
        let asks = self.phone_messages.asks.as_ref().filter(|(id, _)| *id == browser.id && !on);
        let name = tf(cx, "remote.messages_on", &[("browser", &device(&browser.label))]);
        let id = browser.id.clone();
        let switch = switch(format!("messages {id}"), on, name, cx).on_click(cx.listener(move |this, _, window, cx| {
            if !this.steady("messages") {
                return;
            }
            if on {
                let browser = Some(id.clone());
                return this.ask(Request::RemoteMessages { on: false, browser }, window, cx, |_, _, _, _| {});
            }
            // Nothing is turned on by this: the text comes first, and a second press takes it away.
            match this.phone_messages.asks.as_ref().is_some_and(|(open, _)| *open == id) {
                true => this.phone_messages.asks = None,
                false => this.ask_about_messages(id.clone(), false),
            }
            cx.notify();
        }));
        let words = small(cx).flex_1().min_w(u(130.)).child(wrap(t(cx, "remote.messages")));
        let row = div().flex().flex_wrap().items_center().gap(u(12.)).child(words).child(switch);
        Some(div().child(row).children(asks.map(|(_, paired)| self.draw_before_messages(browser, *paired, cx))))
    }

    fn draw_before_messages(&self, browser: &RemoteBrowser, paired: bool, cx: &mut Context<Self>) -> Div {
        let (id, name) = (browser.id.clone(), device(&browser.label));
        let named = |key: &str| tf(cx, key, &[("browser", &name)]);
        let title = if paired { "remote.messages_paired" } else { "remote.messages_ask" };
        let title = div().font_weight(FontWeight::SEMIBOLD).line_height(u(18.)).child(wrap(named(title)));
        let text = ["remote.messages_can", "remote.messages_who", "remote.messages_not_here"].map(|key| note(named(key), cx));
        let no = button("messages-no", t(cx, "talk.not_now"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
            this.phone_messages.asks = None;
            cx.notify();
        }));
        let yes = button("messages-yes", t(cx, "remote.messages_yes"), Kind::Main, cx);
        let yes = yes.on_click(cx.listener(move |this, _, window, cx| {
            if this.steady("messages") {
                // Gone at once: a second press finds nothing.
                this.phone_messages.asks = None;
                let browser = Some(id.clone());
                this.ask(Request::RemoteMessages { on: true, browser }, window, cx, |_, _, _, _| {});
            }
        }));
        let buttons = div().mt(u(6.)).flex().flex_wrap().gap(u(8.)).child(no).child(yes);
        let sight = into_sight_if(self.phone_messages.arrived.clone(), cx.global::<Stops>().scroll.clone());
        let ground = div().relative().mt(u(8.)).p(u(14.)).bg(c(theme(cx).screen)).rounded(u(5.));
        ground.child(title).children(text).child(buttons).child(sight)
    }
}
