//! The accounts of this computer, on the page of the team: which one is active, going on with
//! another one, adding one and taking one away (`identity-3`). The service keeps them and decides.
use gpui::{Context, Div, SharedString, Window, div, prelude::*};
use weavr_app_model::text::printable;
use weavr_client::{Account, AccountView, LinkState, RelayError, RemoteStatus, Request, Response};

use super::dialogs::{body, buttons};
use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, cut, icon_button, small, tip, wrap};
use super::settings_view::note;
use super::shell::Shell;
use super::style::{t, tf, u};

/// What is known of the accounts here.
#[derive(Default)]
pub struct Accounts {
    /// The active one first. Empty where the service tells none: one from before this.
    all: Vec<AccountView>,
    /// Counts how often they were asked for; only the newest answer is taken.
    asked: u64,
    /// The account that is switched to or removed right now, and what is said of it.
    at_work: Option<(String, &'static str)>,
}

impl Accounts {
    fn kept(&self) -> impl Iterator<Item = &AccountView> {
        self.all.iter().filter(|a| !a.active)
    }

    /// What gives the buttons of the page their places.
    pub fn as_drawn(&self) -> String {
        let rows = self.all.iter().map(|a| (&a.id, a.active, a.login_needed)).collect::<Vec<_>>();
        format!("{rows:?} {:?}", self.at_work)
    }

    /// Another one is active, or none: until the service is asked again the list says so too.
    pub fn now_active(&mut self, account: Option<&Account>) {
        match account {
            Some(now) => self.all.iter_mut().for_each(|a| a.active = a.server == now.server && a.login == now.login),
            // Whoever logs out is no longer here.
            None => self.all.retain(|a| !a.active),
        }
    }

    /// The account that a login brought in without making it the active one; `None` where the
    /// lists from before and after it do not say which.
    fn came(&self, before: &[AccountView]) -> Option<AccountView> {
        let was = |a: &AccountView| before.iter().find(|b| b.id == a.id);
        let mut new = self.kept().filter(|a| was(a).is_none_or(|b| b.login_needed && !a.login_needed));
        let first = new.next()?;
        new.next().is_none().then(|| first.clone())
    }
}

impl Shell {
    pub fn load_accounts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_accounts_and(window, cx, |_, _, _| {});
    }

    fn load_accounts_and(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        self.desk.accounts.asked += 1;
        let number = self.desk.accounts.asked;
        self.try_ask(Request::Accounts, window, cx, move |this, reply, window, cx| {
            if this.desk.accounts.asked == number {
                this.desk.accounts.all = match reply {
                    Ok(Response::Accounts { accounts }) => accounts,
                    _ => Vec::new(),
                };
            }
            then(this, window, cx);
        });
    }

    fn on_team_page(&self) -> bool {
        matches!(self.overlay, Some(Overlay::Settings(Page::Team)))
    }

    /// One at a time. `end_live`: its person agreed to what ends.
    fn switch_to(&mut self, to: AccountView, end_live: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.accounts.at_work.is_some() {
            return;
        }
        self.desk.accounts.at_work = Some((to.id.clone(), "accounts.switching"));
        self.desk.trouble = None;
        let request = Request::AccountUse { account: to.id.clone(), end_live };
        self.try_ask(request, window, cx, move |this, reply, window, cx| {
            this.desk.accounts.at_work = None;
            match reply {
                Ok(Response::LoggedIn { account, .. }) => this.now_is(*account, None, true, window, cx),
                Ok(_) => {}
                Err(code) if code == "live_now" => this.ask_to_end(to, window, cx),
                Err(code) if code == "login_needed" => this.refused_as(&to, window, cx),
                Err(code) => {
                    this.account_trouble(&code, cx);
                    this.load_accounts(window, cx);
                }
            }
        });
        cx.notify();
    }

    /// `account` is the active one from now on. `tell`: it took the place of another one.
    pub fn now_is(
        &mut self,
        account: Account,
        relay: Option<RelayError>,
        tell: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let login = printable(&account.login);
        self.look.account = Some(account);
        self.look.link = Some(LinkState::Connecting);
        self.forget_account();
        if tell || relay.is_some() {
            let now = tf(cx, "accounts.now", &[("login", &login)]);
            let text = match relay {
                Some(_) => format!("{now} {}", t(cx, "accounts.login_untold")).into(),
                None => now,
            };
            self.say(text, None, relay.is_some(), cx);
        }
        self.load_accounts(window, cx);
        self.load_team(window, cx);
    }

    /// Nothing changed: something is live. It is asked on the page of the team only, never over
    /// what somebody does by now.
    fn ask_to_end(&mut self, to: AccountView, window: &mut Window, cx: &mut Context<Self>) {
        if self.on_team_page() {
            let ends = self.look.remote.as_ref().map(|status| live(status, cx)).unwrap_or_default();
            return self.open_overlay(Overlay::EndLive(to, ends), window, cx);
        }
        self.say(tf(cx, "accounts.waits", &[("login", &printable(&to.login))]), None, true, cx);
    }

    /// Nothing changed: the server no longer accepts this computer for `to`.
    fn refused_as(&mut self, to: &AccountView, window: &mut Window, cx: &mut Context<Self>) {
        let refused = tf(cx, "accounts.refused", &[("login", &printable(&to.login))]);
        if self.on_team_page() {
            self.add_account(to.server.clone(), window, cx);
            self.desk.trouble = Some(refused);
        } else {
            self.say(refused, None, true, cx);
        }
    }

    /// On the page if that is open, else over the terminals.
    fn account_trouble(&mut self, code: &str, cx: &mut Context<Self>) {
        match self.on_team_page() {
            true => self.team_trouble(code, cx),
            false => self.say_refusal(code, cx),
        }
    }

    /// A login brought in an account that is not the active one yet, for something is live.
    pub fn kept_only(&mut self, before: Vec<AccountView>, window: &mut Window, cx: &mut Context<Self>) {
        self.load_accounts_and(window, cx, move |this, window, cx| match this.desk.accounts.came(&before) {
            Some(new) => this.ask_to_end(new, window, cx),
            None => this.say(t(cx, "accounts.kept_only"), None, true, cx),
        });
    }

    pub fn accounts_here(&self) -> Vec<AccountView> {
        self.desk.accounts.all.clone()
    }

    fn remove_account(&mut self, account: AccountView, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk.accounts.at_work.is_some() || !self.steady("sure") {
            return;
        }
        self.open_settings_page(Page::Team, window, cx);
        self.desk.accounts.at_work = Some((account.id.clone(), "accounts.removing"));
        let request = Request::AccountRemove { account: account.id.clone() };
        self.try_ask(request, window, cx, move |this, reply, window, cx| {
            this.desk.accounts.at_work = None;
            let untold = match reply {
                Ok(Response::LoggedOut { relay }) => Ok(relay.is_some()),
                // Somebody was faster.
                Err(code) if code == "account_not_found" => Ok(false),
                Err(code) => Err(code),
                Ok(_) => return,
            };
            match untold {
                Ok(untold) => {
                    let key = if untold { "accounts.removed_untold" } else { "accounts.removed" };
                    let words = [("login", &*printable(&account.login)), ("server", &*printable(&account.server))];
                    this.say(tf(cx, key, &words), None, untold, cx);
                }
                Err(code) => this.account_trouble(&code, cx),
            }
            this.load_accounts(window, cx);
        });
        cx.notify();
    }

    // ---- the page ----

    /// The accounts in rows and the way to one more. Without an active one only those that are kept.
    pub fn draw_accounts(&self, cx: &mut Context<Self>) -> Div {
        let accounts = &self.desk.accounts;
        let active = self.logged_in();
        let some_kept = accounts.kept().next().is_some();
        let rows = accounts.all.iter().filter(|a| some_kept && (active || !a.active));
        let rows = rows.map(|a| self.draw_account(a, cx)).collect::<Vec<_>>();
        let about = (some_kept && active).then(|| note(t(cx, "accounts.about"), cx));
        let title = (some_kept && !active).then(|| note(t(cx, "accounts.here"), cx));
        let add = active.then(|| {
            let add = self.act_button("add-account", "accounts.add", Kind::Plain, cx, |this, window, cx| {
                if let Some(account) = this.look.account.as_ref().filter(|_| this.desk.accounts.at_work.is_none()) {
                    this.add_account(account.server.clone(), window, cx);
                }
            });
            let waits = accounts.at_work.is_some();
            div().mt(u(4.)).flex().when(waits, |d| d.opacity(0.5)).child(add)
        });
        div().children(title).children(rows).children(about).children(add)
    }

    fn draw_account(&self, account: &AccountView, cx: &mut Context<Self>) -> Div {
        let accounts = &self.desk.accounts;
        let login = printable(&account.login);
        let named = [("login", login.as_str())];
        let elsewhere = accounts.all.iter().any(|other| other.server != account.server);
        let server = elsewhere.then(|| small(cx).child(cut(printable(&account.server))));
        let who = div().flex_1().min_w_0().child(cut(format!("@{login}"))).children(server);
        let row = div().min_h(u(36.)).py(u(3.)).flex().items_center().gap(u(8.)).child(who);
        let says = |key: &str| small(cx).flex_none().child(wrap(t(cx, key)));
        if let Some((_, key)) = accounts.at_work.as_ref().filter(|(id, _)| *id == account.id) {
            return row.child(says(key));
        }
        if account.active {
            return row.child(says("accounts.active"));
        }
        let (state, label, name) = match account.login_needed {
            true => (Some(says("accounts.login_needed")), "accounts.log_in", "accounts.log_in_as"),
            false => (None, "accounts.switch", "accounts.switch_to"),
        };
        // One at a time.
        let waits = accounts.at_work.is_some();
        let to = account.clone();
        let go = button(format!("use-account {}", account.id), t(cx, label), Kind::Plain, cx)
            .aria_label(tf(cx, name, &named))
            .when(waits, |d| d.opacity(0.5))
            .on_click(cx.listener(move |this, _, window, cx| {
                if !this.steady("team") || this.desk.accounts.at_work.is_some() {
                    return;
                }
                match to.login_needed {
                    true => this.add_account(to.server.clone(), window, cx),
                    false => this.switch_to(to.clone(), false, window, cx),
                }
            }));
        let gone = account.clone();
        let remove = tf(cx, "accounts.remove", &named);
        let remove = icon_button(format!("remove-account {}", account.id), "close", remove.clone(), cx)
            .debug_selector(|| format!("button {remove}"))
            .tooltip(tip(remove.clone()))
            .when(waits, |d| d.opacity(0.5))
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.steady("team") && this.desk.accounts.at_work.is_none() {
                    this.open_overlay(Overlay::RemoveAccount(gone.clone()), window, cx);
                }
            }));
        row.children(state).child(go).child(remove)
    }

    // ---- the questions ----

    pub fn remove_account_words(account: &AccountView, cx: &gpui::App) -> (SharedString, SharedString) {
        let named = [("login", &*printable(&account.login))];
        (tf(cx, "accounts.remove_title", &named), t(cx, "accounts.remove_what"))
    }

    pub fn draw_remove_account(&self, account: &AccountView, cx: &mut Context<Self>) -> Div {
        let gone = account.clone();
        let yes = button("remove-account-yes", t(cx, "accounts.remove_yes"), Kind::Danger, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.remove_account(gone.clone(), window, cx)));
        let (title, what) = Self::remove_account_words(account, cx);
        self.draw_sure(title, what, yes, cx)
    }

    /// The title, and the lines below it: what would end.
    pub fn end_live_words(to: &AccountView, ends: &[SharedString], cx: &gpui::App) -> (SharedString, Vec<SharedString>) {
        let title = tf(cx, "accounts.switch_title", &[("login", &printable(&to.login))]);
        let first = t(cx, if ends.is_empty() { "accounts.ends_something" } else { "accounts.ends" });
        (title, std::iter::once(first).chain(ends.iter().cloned()).collect())
    }

    pub fn draw_end_live(&self, to: &AccountView, ends: &[SharedString], cx: &mut Context<Self>) -> Div {
        let (title, lines) = Self::end_live_words(to, ends, cx);
        let lines = lines.into_iter().map(|line| wrap(line).line_height(u(19.)));
        let to = to.clone();
        let yes = button("end-live-yes", t(cx, "accounts.end_and_switch"), Kind::Danger, cx).on_click(cx.listener(
            move |this, _, window, cx| {
                if this.steady("sure") {
                    this.open_settings_page(Page::Team, window, cx);
                    this.switch_to(to.clone(), true, window, cx);
                }
            },
        ));
        body(440.)
            .child(self.draw_title(title, cx))
            .child(div().flex().flex_col().gap(u(4.)).children(lines))
            .child(buttons().child(yes).child(self.draw_cancel(cx)))
    }
}

/// What a switch would end.
fn live(status: &RemoteStatus, cx: &gpui::App) -> Vec<SharedString> {
    let browsers = status.connected.iter().map(|b| tf(cx, "accounts.live_browser", &[("browser", &printable(&b.label))]));
    let shared = status.shared.iter().filter(|s| !s.ended).map(|s| {
        let words = [("terminal", &*printable(&s.alias)), ("login", &*printable(&s.login))];
        tf(cx, "accounts.live_terminal", &words)
    });
    browsers.chain(shared).collect()
}
