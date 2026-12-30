//! The account and the team: a page of the settings. Nothing here is needed for local work
//! (WR-PRD-01), and without an account nothing is asked of the server before a person opens this
//! page or shares.
use std::collections::HashSet;
use std::time::Duration;

use gpui::{AnyElement, ClickEvent, ClipboardItem, Context, Div, FontWeight, SharedString, Window, div, prelude::*};
use serde_json::Value;
use weavr_app_model::guests::BETWEEN;
use weavr_app_model::live_code::LiveCode;
use weavr_app_model::share::Teammate;
use weavr_app_model::talk::{Person, known, people};
use weavr_app_model::team::{Member, Team, Theirs, members, safe_address, teams, theirs};
use weavr_app_model::text::printable;
use weavr_app_model::time::from_iso;
use weavr_client::{AccountView, KnownPerson, LinkState, Request, Response};

use super::accounts_view::Accounts;
use super::column::ago;
use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, cut, icon, small, wrap};
use super::questions_view::left;
use super::settings_view::note;
use super::shell::{Shell, now_ms, refusal};
use super::style::{c, mono_font, t, tf, theme, u};

/// Where an account lives unless another server is named.
const SERVER: &str = "https://app.weavr.dev";

/// The least width for the words about what a teammate shares.
const WORDS: f32 = 190.;

/// A login that waits for its owner to confirm the code in a browser.
pub struct Login {
    pub code: String,
    pub address: String,
    /// Who stays active until another account is confirmed.
    stays: Option<String>,
    /// The accounts that were here before it.
    before: Vec<AccountView>,
    /// It is to bring this computer another key.
    for_a_key: bool,
}

/// What is known of the account's teams. It is what the server said at `seen_ms`.
#[derive(Default)]
pub struct Desk {
    server: Option<String>,
    pub login: Option<Login>,
    pub accounts: Accounts,
    /// The number of the login that is waited for; the wait for any other ends.
    waits: u64,
    teams: Vec<Team>,
    active: Option<String>,
    members: Vec<Member>,
    /// The accounts that this computer does not know yet, of every team it was told about.
    unknown: HashSet<String>,
    /// The same people, as messages know them.
    people: Vec<Person>,
    /// The team they are in.
    members_of: Option<String>,
    /// What teammates share with this person; `None` until it was asked.
    pub theirs: Option<Vec<Theirs>>,
    pub asking_theirs: bool,
    /// New ones that nobody was told of yet.
    pub untold: Vec<String>,
    seen_ms: Option<i64>,
    pub loading: bool,
    pub trouble: Option<SharedString>,
    /// Another account was wanted, and the one that is here was confirmed again.
    same: bool,
    /// A login was to bring this computer another key, and the service took it for the one it has.
    no_new_key: bool,
    /// An invite that was just made here and that nobody has used yet.
    pub invite: Option<Invite>,
    asking_members: bool,
    /// The people and their computers, as this computer knows them; none from a service that does not
    /// say.
    pub computers: Vec<KnownPerson>,
    /// Why the service cannot say it now, in place of them.
    pub no_computers: Option<SharedString>,
}

pub struct Invite {
    pub link: String,
    /// Whom it is for; without a name whoever has it first.
    pub login: Option<String>,
}

impl Desk {
    /// The team one works with here; in a single one that is it.
    pub fn team(&self) -> Option<&Team> {
        let active = self.teams.iter().find(|t| Some(&t.id) == self.active.as_ref());
        active.or_else(|| self.teams.first().filter(|_| self.teams.len() == 1))
    }

    pub fn teams(&self) -> &[Team] {
        &self.teams
    }

    /// The team whose people are known.
    pub fn members_of(&self) -> Option<&str> {
        self.members_of.as_deref()
    }

    pub fn people(&self) -> &[Person] {
        &self.people
    }

    pub fn unknown(&self) -> &HashSet<String> {
        &self.unknown
    }

    /// What the service says of the members of a team, whichever it is.
    pub fn know(&mut self, reply: &Value) {
        for (account, is_known) in known(reply) {
            if is_known {
                self.unknown.remove(account);
            } else {
                self.unknown.insert(account.to_owned());
            }
        }
    }

    /// What gives the buttons of the page their places.
    pub fn as_drawn(&self) -> String {
        let teams = self.teams.iter().map(|team| &team.id).collect::<Vec<_>>();
        let theirs = self.theirs.iter().flatten().map(|share| &share.id).collect::<Vec<_>>();
        let lines = (self.invite.is_some(), self.login.is_some(), self.trouble.is_some(), self.same, self.no_new_key);
        let accounts = self.accounts.as_drawn();
        let computers = (&self.computers, &self.no_computers);
        format!("{:?} {teams:?} {:?} {theirs:?} {lines:?} {accounts} {computers:?}", self.active, self.members)
    }

    /// Weavr's server, or the one its people run themselves (`WEAVR_SERVER`, or typed here).
    pub fn server(&self) -> String {
        let named = || std::env::var("WEAVR_SERVER").ok().filter(|s| !s.is_empty());
        self.server.clone().or_else(named).unwrap_or_else(|| SERVER.to_owned())
    }

    pub fn use_server(&mut self, typed: &str) {
        let typed = typed.trim().trim_end_matches('/');
        let whole = if typed.contains("://") { typed.to_owned() } else { format!("https://{typed}") };
        self.server = (!typed.is_empty()).then_some(whole);
    }
}

impl Shell {
    /// Whether this computer has an account that still works.
    pub fn logged_in(&self) -> bool {
        self.look.account.is_some() && !matches!(self.look.link, Some(LinkState::Removed | LinkState::CredentialMissing))
    }

    /// The account of this computer: names may change, and are not the same at every server.
    pub fn whose(&self) -> Option<(String, String)> {
        self.look.account.as_ref().map(|a| (a.server.clone(), a.account_id.clone()))
    }

    /// Asks for the account that is here. What is answered when another one took its place is
    /// nothing for that one.
    pub fn ask_as_now(
        &mut self,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Shell, Result<Response, String>, &mut Window, &mut Context<Shell>) + 'static,
    ) {
        let whose = self.whose();
        self.try_ask(request, window, cx, move |this, reply, window, cx| {
            if this.whose() == whose {
                then(this, reply, window, cx);
            }
        });
    }

    /// Another account is here, or none: nothing of the one before is shown, and what the new one
    /// has had for long is no news.
    pub fn forget_account(&mut self) {
        let desk = std::mem::take(&mut self.desk);
        let mut accounts = desk.accounts;
        accounts.now_active(self.look.account.as_ref());
        self.desk = Desk { server: desk.server, login: desk.login, accounts, waits: desk.waits, ..Desk::default() };
        self.talks.forget_account();
        self.live_code.iter_mut().for_each(LiveCode::leave);
        self.phone_messages = Default::default();
        // Its rooms are those of another person.
        (self.talks.panel.room, self.talks.panel.chosen) = (None, None);
        self.heard = false;
    }

    /// Everybody else in the team whom the server can be told of by name.
    pub fn teammates(&self) -> Vec<Teammate> {
        let me = self.look.account.as_ref().map(|a| (a.account_id.clone(), a.login.to_lowercase()));
        let is_me = |m: &Member| me.as_ref().is_some_and(|(id, login)| m.account == *id || m.login.to_lowercase() == *login);
        // Those of another team are nobody to choose from in this one.
        let known = self.desk.team().is_some_and(|team| self.desk.members_of.as_ref() == Some(&team.id));
        let others = self.desk.members.iter().filter(|m| known && !is_me(m) && !m.called_is_another);
        let one = |m: &Member| Teammate { account: m.account.clone(), login: m.login.clone(), called: m.called.clone() };
        others.map(one).collect()
    }

    /// Asks the server for the teams, then for the members of the active one and what is shared.
    pub fn load_team(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.logged_in() || self.desk.loading {
            return;
        }
        self.desk.loading = true;
        self.desk.trouble = None;
        self.ask_as_now(Request::Teams, window, cx, |this, reply, window, cx| {
            match reply {
                Ok(Response::Teams { teams: list, active }) => {
                    this.desk.teams = teams(&list);
                    this.desk.active = active;
                    this.settle_share();
                }
                Ok(_) => {}
                Err(code) => return this.team_trouble(&code, cx),
            }
            let Some(team) = this.desk.team().map(|t| t.id.clone()) else {
                this.desk.members.clear();
                this.load_computers(window, cx);
                return this.team_seen();
            };
            this.ask_as_now(Request::TeamMembers { team: team.clone() }, window, cx, |this, reply, window, cx| {
                match reply {
                    Ok(Response::Json { value }) => {
                        this.desk.know(&value);
                        this.desk.people = people(&value);
                        this.on_members(team, members(&value), cx);
                        this.load_computers(window, cx);
                    }
                    Ok(_) => {}
                    Err(code) => return this.team_trouble(&code, cx),
                }
                this.ask_as_now(Request::TeamSessions, window, cx, |this, reply, window, cx| match reply {
                    Ok(Response::Json { value }) => {
                        this.on_team_shares(theirs(&value), window, cx);
                        this.team_seen();
                    }
                    Ok(_) => this.team_seen(),
                    Err(code) => this.team_trouble(&code, cx),
                });
            });
        });
        cx.notify();
    }

    /// Who is in the team, while somebody looks at it or a link waits to be used.
    pub fn look_at_members(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let looks = matches!(self.overlay, Some(Overlay::Settings(Page::Team) | Overlay::Team)) || self.in_messages(window, cx);
        let wanted = self.logged_in() && (looks || self.desk.invite.is_some()) && !self.desk.loading;
        let Some(team) = self.desk.team().map(|t| t.id.clone()).filter(|_| wanted) else { return };
        if std::mem::replace(&mut self.desk.asking_members, true) {
            return;
        }
        let reply = self.link.ask(Request::TeamMembers { team: team.clone() });
        cx.spawn_in(window, async move |this, cx| {
            let reply = reply.await;
            let _ = this.update_in(cx, |this, _, cx| {
                this.desk.asking_members = false;
                // The team may be another one by now, or none.
                let same = this.desk.team().is_some_and(|t| t.id == team);
                if let Ok(Ok(Response::Json { value })) = reply
                    && same
                {
                    this.desk.know(&value);
                    this.desk.people = people(&value);
                    this.on_members(team, members(&value), cx);
                    this.desk.seen_ms = Some(now_ms());
                }
            });
        })
        .detach();
    }

    /// Says who is new, and takes away the link that they used.
    fn on_members(&mut self, team: String, list: Vec<Member>, cx: &mut Context<Self>) {
        if self.desk.members == list && self.desk.members_of.as_ref() == Some(&team) {
            return;
        }
        let before = std::mem::replace(&mut self.desk.members, list);
        if self.desk.members_of.replace(team.clone()) == Some(team) {
            // Another name of somebody who was there is nobody new.
            let same = |a: &Member, b: &Member| a.login == b.login || !a.account.is_empty() && a.account == b.account;
            let new = |m: &&Member| before.iter().all(|old| !same(old, m));
            let new: Vec<String> = self.desk.members.iter().filter(new).map(|m| m.login.clone()).collect();
            let name = self.desk.team().map(|t| t.name.clone()).unwrap_or_default();
            for login in new {
                let used = |invite: &mut Invite| invite.login.as_ref().is_none_or(|l| l.eq_ignore_ascii_case(&login));
                self.desk.invite.take_if(used);
                self.say(tf(cx, "team.has_joined", &[("who", &login), ("team", &name)]), None, false, cx);
            }
        }
        self.settle_share();
        cx.notify();
    }

    fn team_seen(&mut self) {
        self.desk.loading = false;
        self.desk.seen_ms = Some(now_ms());
    }

    pub fn team_trouble(&mut self, code: &str, cx: &mut Context<Self>) {
        self.desk.loading = false;
        self.desk.trouble = Some(refusal(code, cx));
    }

    // ---- logging in and out ----

    fn log_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (server, name) = (self.desk.server(), computer());
        let request = Request::LoginStart { server, name, dev: None, replace_removed: true, change: false };
        self.start_login(request, window, cx);
    }

    /// The key of this computer is gone, and a new login brings another (`conversation-10` K-1). The
    /// account works meanwhile, so that its person has to go on only where they press.
    pub fn log_in_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let server = self.look.account.as_ref().map_or_else(|| self.desk.server(), |account| account.server.clone());
        let request = Request::LoginStart { server, name: computer(), dev: None, replace_removed: true, change: true };
        self.open_settings_page(Page::Team, window, cx);
        self.start_login(request, window, cx);
    }

    /// The account that is active is kept, and stays active until the other one is confirmed.
    pub fn add_account(&mut self, server: String, window: &mut Window, cx: &mut Context<Self>) {
        self.start_login(Request::AccountAdd { server, name: computer(), dev: None }, window, cx);
    }

    fn start_login(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        // A login that brings a new key is of the same account: none has to be told apart.
        let (is_other, stays_logged_in) = (matches!(request, Request::AccountAdd { .. }), self.logged_in());
        let stays = self.look.account.as_ref().filter(|_| is_other && stays_logged_in).map(|a| printable(&a.login));
        let before = self.accounts_here();
        let for_a_key = !is_other && stays_logged_in;
        (self.desk.trouble, self.desk.same, self.desk.no_new_key) = (None, false, false);
        self.desk.waits += 1;
        let number = self.desk.waits;
        self.try_ask(request, window, cx, move |this, reply, window, cx| match reply {
            Ok(Response::LoginStarted { login, user_code, verification_uri }) if this.desk.waits == number => {
                let (code, address) = (printable(&user_code), printable(&verification_uri));
                this.desk.login = Some(Login { code, address, stays, before, for_a_key });
                this.open_address(cx);
                this.wait_for_login(login, number, 1000, window, cx);
            }
            Ok(_) => {}
            Err(code) => this.team_trouble(&code, cx),
        });
    }

    fn open_address(&mut self, cx: &mut Context<Self>) {
        let Some(address) = self.desk.login.as_ref().map(|l| l.address.clone()) else { return };
        if safe_address(&address) {
            cx.open_url(&address);
        } else {
            self.desk.trouble = Some(t(cx, "team.unsafe_address"));
        }
    }

    /// Asks again and again whether the code was confirmed, until it was or nobody waits.
    fn wait_for_login(&mut self, login: String, number: u64, after_ms: u64, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(after_ms.clamp(500, 30_000))).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.desk.waits != number {
                    return;
                }
                let request = Request::LoginWait { login: login.clone() };
                this.try_ask(request, window, cx, move |this, reply, window, cx| {
                    if this.desk.waits != number {
                        return;
                    }
                    match reply {
                        Ok(Response::LoginWaiting { again_in_ms }) => this.wait_for_login(login, number, again_in_ms, window, cx),
                        Ok(Response::LoggedIn { account, same, relay }) => {
                            let login = this.desk.login.take();
                            let changed = login.as_ref().is_some_and(|login| login.stays.is_some());
                            if same && login.is_some_and(|login| login.for_a_key) {
                                this.desk.no_new_key = true;
                                return cx.notify();
                            }
                            if same {
                                return this.same_again(&account.login, cx);
                            }
                            this.now_is(*account, relay, changed, window, cx);
                        }
                        Ok(_) => this.desk.login = None,
                        Err(code) if code == "live_now" => {
                            let before = this.desk.login.take().map(|login| login.before).unwrap_or_default();
                            this.kept_only(before, window, cx);
                        }
                        Err(code) => {
                            this.desk.login = None;
                            this.team_trouble(&code, cx);
                        }
                    }
                });
            });
        })
        .detach();
    }

    /// The browser was logged in at GitHub with the account that is here.
    fn same_again(&mut self, login: &str, cx: &mut Context<Self>) {
        self.desk.same = true;
        if !matches!(self.overlay, Some(Overlay::Settings(Page::Team))) {
            self.say(tf(cx, "team.same_again", &[("login", &printable(login))]), None, true, cx);
        }
        cx.notify();
    }

    fn stop_waiting(&mut self, cx: &mut Context<Self>) {
        self.desk.waits += 1;
        self.desk.login = None;
        cx.notify();
    }

    fn log_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.steady("sure") {
            return;
        }
        self.open_settings_page(Page::Team, window, cx);
        self.ask(Request::Logout, window, cx, |this, reply, window, cx| {
            this.look.account = None;
            this.forget_account();
            this.stop_waiting(cx);
            this.load_accounts(window, cx);
            let told = !matches!(reply, Response::LoggedOut { relay: Some(_) });
            let key = if told { "team.logged_out" } else { "team.logged_out_only_here" };
            this.say(t(cx, key), None, !told, cx);
        });
    }

    pub fn draw_log_out(&self, cx: &mut Context<Self>) -> Div {
        let yes = button("log-out-yes", t(cx, "team.log_out"), Kind::Danger, cx)
            .on_click(cx.listener(|this, _, window, cx| this.log_out(window, cx)));
        self.draw_sure(t(cx, "team.log_out_title"), self.log_out_words(cx), yes, cx)
    }

    pub fn log_out_words(&self, cx: &gpui::App) -> SharedString {
        let what = t(cx, "team.log_out_what");
        match self.accounts_here().len() {
            0 | 1 => what,
            _ => format!("{what} {}", t(cx, "accounts.others_stay")).into(),
        }
    }

    // ---- the page ----

    pub fn copy_button(&self, id: &'static str, label: &str, text: String, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        button(id, t(cx, label), Kind::Plain, cx).on_click(cx.listener(move |this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            this.say(t(cx, "team.copied"), None, false, cx);
        }))
    }

    pub fn act_button(
        &self,
        id: impl Into<gpui::ElementId>,
        label: &str,
        kind: Kind,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    ) -> AnyElement {
        button(id, t(cx, label), kind, cx)
            .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
            .into_any_element()
    }

    pub fn draw_team(&self, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let trouble = self.desk.trouble.clone().map(|text| {
            let sign = div().pt(u(1.)).child(icon("sign-waiting", 14., c(t_.danger)));
            div().py(u(8.)).flex().gap(u(8.)).child(sign).child(wrap(text).flex_1().line_height(u(18.)))
        });
        let page = div().children(trouble);
        if let Some(login) = &self.desk.login {
            return page.child(self.draw_login(login, cx));
        }
        let lost = match self.look.link {
            Some(LinkState::Removed) => Some("team.removed"),
            Some(LinkState::CredentialMissing) => Some("team.no_credential"),
            _ => None,
        };
        let Some(account) = self.look.account.clone().filter(|_| lost.is_none()) else {
            let log_in = self.act_button("log-in", "team.log_in", Kind::Main, cx, Self::log_in);
            let other = self.act_button("other-server", "team.other_server", Kind::Plain, cx, Self::open_server);
            let server = self.desk.server();
            let server = server.strip_prefix("https://").unwrap_or(&server);
            return page
                .child(note(t(cx, lost.unwrap_or("team.about")), cx))
                .child(div().mt(u(8.)).flex().flex_wrap().gap(u(8.)).child(log_in).child(other))
                .child(small(cx).mt(u(10.)).child(format!("{}: {server}", t(cx, "team.server"))))
                .child(self.draw_accounts(cx).mt(u(14.)));
        };
        let who = [("login", account.login.as_str()), ("device", account.device_name.as_str())];
        let same = self.desk.same.then(|| {
            let server = account.server.clone();
            let again = self.act_button("change-again", "team.change_again", Kind::Main, cx, move |this, window, cx| {
                this.add_account(server.clone(), window, cx);
            });
            let text = tf(cx, "team.same_again", &[("login", &printable(&account.login))]);
            let row = div().mb(u(8.)).p(u(12.)).bg(c(t_.screen)).rounded(u(5.)).flex().items_center().gap(u(12.));
            row.child(wrap(text).flex_1().min_w_0().line_height(u(18.))).child(again)
        });
        let no_key = self.desk.no_new_key.then(|| {
            let row = div().mb(u(8.)).p(u(12.)).bg(c(t_.screen)).rounded(u(5.));
            row.child(wrap(t(cx, "sealed.no_new_key")).line_height(u(18.)))
        });
        let mut page = page.children(same).children(no_key).child(note(tf(cx, "team.logged_in_as", &who), cx));
        if let Some(LinkState::Disconnected { .. }) = self.look.link {
            page = page.child(note(t(cx, "team.is_offline"), cx));
        }
        page = page.child(self.draw_accounts(cx)).child(self.draw_team_itself(cx)).children(self.draw_computers(cx));
        page = page.children(self.draw_tells_read(cx));
        let theirs: Vec<_> = self.their_shares().iter().map(|s| self.draw_theirs(s, cx)).collect();
        let held = self.draw_held(self.shares.all(), cx);
        let none = |empty: bool, key: &str, cx: &Context<Self>| empty.then(|| note(t(cx, key), cx));
        page = page.child(heading("team.you_share", cx)).children(none(held.is_empty(), "team.nothing_yours", cx)).children(held);
        if self.desk.team().is_some() {
            let empty = none(theirs.is_empty() && !self.desk.loading, "team.nothing_shared", cx);
            page = page.child(heading("team.shared_with_you", cx)).children(empty).children(theirs);
        }
        let seen = match self.desk.seen_ms {
            _ if self.desk.loading => t(cx, "team.loading"),
            Some(ms) => tf(cx, "team.seen", &[("when", &ago(ms, now_ms(), cx))]),
            None => SharedString::default(),
        };
        let reload = self.act_button("reload", "team.reload", Kind::Plain, cx, |this, window, cx| {
            this.load_page(Page::Team, window, cx);
        });
        let log_out = self.act_button("log-out", "team.log_out", Kind::Plain, cx, |this, window, cx| {
            this.open_overlay(Overlay::LogOut, window, cx);
        });
        let foot = div().mt(u(18.)).flex().flex_wrap().items_center().gap(u(8.)).child(small(cx).flex_1().child(seen));
        page.child(foot.child(reload).child(log_out))
    }

    fn draw_login(&self, login: &Login, cx: &mut Context<Self>) -> Div {
        let what = tf(cx, "team.code_what", &[("address", &login.address)]);
        let code = div().font(mono_font(true, false, cx)).text_size(u(26.)).line_height(u(36.)).child(login.code.clone());
        let open = self.act_button("open-page", "team.open_page", Kind::Main, cx, |this, _, cx| this.open_address(cx));
        let copy = self.copy_button("copy-code", "team.copy_code", login.code.clone(), cx);
        let stop = self.act_button("stop", "team.stop", Kind::Plain, cx, |this, _, cx| this.stop_waiting(cx));
        let waits = match &login.stays {
            Some(stays) => tf(cx, "team.change_wait", &[("login", stays)]),
            None => t(cx, "team.code_wait"),
        };
        div()
            .child(note(what, cx))
            .child(div().mt(u(4.)).p(u(14.)).bg(c(theme(cx).screen)).rounded(u(5.)).child(code))
            .children(login.stays.as_ref().map(|_| note(t(cx, "team.change_github"), cx)))
            .child(note(waits, cx))
            .child(div().mt(u(8.)).flex().flex_wrap().gap(u(8.)).child(open).child(copy).child(stop))
    }

    fn draw_team_itself(&self, cx: &mut Context<Self>) -> Div {
        let create = self.act_button("create-team", "team.create", Kind::Plain, cx, Self::open_create_team);
        let join = self.act_button("join-team", "team.join", Kind::Plain, cx, Self::open_join_team);
        let mut actions = vec![create, join];
        let mut out = div();
        let team = self.desk.team();
        match team {
            Some(team) => {
                out = out.child(heading_text(team.name.clone().into(), cx));
                for m in &self.desk.members {
                    let name = name_words(&m.login, m.called.as_deref(), cx);
                    // Of two names neither is cut away.
                    let name = if m.called.is_some() { wrap(name) } else { cut(name) };
                    let row = div().min_h(u(28.)).flex().items_center().gap(u(10.)).child(name.flex_1());
                    out = out.child(row.child(small(cx).flex_none().child(wrap(t(cx, m.role)))));
                }
                if team.invites {
                    actions.insert(0, self.act_button("invite", "team.invite", Kind::Plain, cx, Self::open_invite));
                }
            }
            None if self.desk.seen_ms.is_none() => return out,
            None => {
                let key = if self.desk.teams.is_empty() { "team.none" } else { "team.choose" };
                out = out.child(note(t(cx, key), cx));
            }
        }
        for other in self.desk.teams.iter().filter(|x| Some(&x.id) != team.map(|t| &t.id)) {
            let id = other.id.clone();
            let take = button(format!("use-team {id}"), t(cx, "team.use"), Kind::Plain, cx);
            let take =
                take.when(self.ending.contains(&id), |d| d.opacity(0.5)).on_click(cx.listener(move |this, _, window, cx| {
                    if this.steady("team") {
                        let used = id.clone();
                        this.end_one(&id, Request::TeamUse { team: id.clone() }, window, cx, move |this, window, cx| {
                            this.ending.remove(&used);
                            this.load_team(window, cx);
                        });
                    }
                }));
            out = out.child(div().py(u(5.)).flex().items_center().child(cut(other.name.clone()).flex_1()).child(take));
        }
        if let Some(Invite { link, login }) = &self.desk.invite {
            let copy = self.copy_button("copy-link", "team.copy_link", link.clone(), cx);
            let invited = match login {
                Some(login) => tf(cx, "team.invited_who", &[("who", login)]),
                None => t(cx, "team.invited"),
            };
            let words = div().flex_1().min_w_0().child(wrap(invited)).child(small(cx).child(cut(link.clone())));
            let row = div().mt(u(8.)).p(u(12.)).bg(c(theme(cx).screen)).rounded(u(5.)).flex().items_center().gap(u(12.));
            out = out.child(row.child(words).child(copy));
        }
        out.child(div().mt(u(10.)).flex().flex_wrap().gap(u(8.)).children(actions))
    }

    /// Somebody else's terminal always says whose it is and where (WR-UI-02).
    fn draw_theirs(&self, share: &Theirs, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let what = small(cx).child(cut(format!("{} · {}", share.device, t(cx, share.state))));
        let end = share.live.as_ref().and_then(|live| from_iso(live.until.as_deref()?));
        let end = end.map(|end| tf(cx, "share.ends", &[("when", &left(end - now_ms(), cx))]));
        let mut may: Vec<_> = share.may().into_iter().map(|key| t(cx, key)).collect();
        // Beside what ends then: what else is shared has an end of its own.
        may.splice(1..1, end);
        let may = small(cx).child(wrap(may.join(BETWEEN)));
        // In a small window the buttons go below them.
        let words = div().flex_1().min_w(u(WORDS)).child(cut(format!("@{} · {}", share.owner, share.name)));
        let words = words.child(what).child(may);
        let watch = share.live.as_ref().map(|_| {
            let id = share.id.clone();
            button(format!("watch {} {id}", share.owner), t(cx, "theirs.watch"), Kind::Plain, cx).h(u(26.)).on_click(cx.listener(
                move |this, ev: &ClickEvent, _, cx| {
                    if ev.click_count() < 2 {
                        this.watch_theirs(&id, cx);
                    }
                },
            ))
        });
        let ask = share.can_be_asked().then(|| {
            let share = share.clone();
            let begun = self.begun(&share.owner, &share.id).is_some();
            let label = match share.has_no_agent() {
                _ if begun => "asked.finish",
                true => "asked.ask_owner",
                false => "asked.ask",
            };
            button(format!("ask {} {}", share.owner, share.id), t(cx, label), Kind::Plain, cx)
                .h(u(26.))
                .on_click(cx.listener(move |this, _, window, cx| this.open_ask(share.clone(), window, cx)))
        });
        let row = div().py(u(7.)).flex().flex_wrap().items_center().gap(u(10.)).border_b_1().border_color(c(t_.line));
        let buttons = div().flex().flex_wrap().gap(u(8.)).children(watch).children(ask);
        row.child(icon("terminal", 14., c(t_.muted))).child(words).child(buttons)
    }
}

/// Somebody under the name that this computer knows, and what the server calls them now beside it.
pub fn name_words(login: &str, called: Option<&str>, cx: &gpui::App) -> SharedString {
    match called {
        Some(called) => tf(cx, "team.now_called", &[("login", login), ("called", called)]),
        None => format!("@{login}").into(),
    }
}

/// What this computer is called in an account.
fn computer() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "computer".into())
}

fn heading(key: &str, cx: &gpui::App) -> Div {
    heading_text(t(cx, key), cx)
}

fn heading_text(text: SharedString, _: &gpui::App) -> Div {
    div().mt(u(18.)).mb(u(4.)).font_weight(FontWeight::SEMIBOLD).child(text)
}
