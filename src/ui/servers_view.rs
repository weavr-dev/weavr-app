//! The servers that the person reaches with their own `ssh` (`session-21`): their part of the list with
//! what runs there, and the page of the settings where they are added. The service looks at them; a
//! terminal of one is an ordinary terminal here that shows it.
use std::path::PathBuf;
use std::time::Duration;

use gpui::{Context, Div, Entity, FontWeight, Role, SharedString, Stateful, Window, div, prelude::*};
use weavr_client::{Request, Response, ServerSession, ServerView, is_server_name};
use weavr_types::Stage;

use super::agents::badge_alone;
use super::dialogs::segments;
use super::field::Field;
use super::mods_view::field_box;
use super::overlay::{Overlay, Page};
use super::parts::{Kind, button, cut, icon_button, small, tip, wrap};
use super::settings_view::note;
use super::shell::{Place, Service, Shell, in_front};
use super::stops::stop;
use super::style::{c, t, tf, theme, u};

/// The contract of a service that reaches them.
const KNOWS: u32 = 35;
const LOOK: Duration = Duration::from_secs(3);
/// More terminals of one server are not listed.
const MOST_ROWS: usize = 40;

#[derive(Default)]
pub struct Servers {
    /// `None` until the service told.
    pub told: Option<Vec<ServerView>>,
    /// The names of those whose rows are not shown.
    folded: Vec<String>,
    asking: bool,
    looks: Option<gpui::Task<()>>,
    field: Option<Entity<Field>>,
    wrong: bool,
    /// The name of the one that waits for a yes to be taken out.
    sure: Option<String>,
    /// Where a new terminal is being started: the server, and the folder there.
    starting: Option<(String, Option<PathBuf>)>,
}

impl Servers {
    /// What can be pressed on the page, and where.
    pub fn state(&self) -> String {
        let told = self.told.iter().flatten().map(|one| (&one.name, one.here, &one.trouble, &one.workspaces));
        format!("{:?} {:?} {:?} {}", told.collect::<Vec<_>>(), self.sure, self.starting, self.wrong)
    }
}

fn stage_words(stage: Option<Stage>, cx: &gpui::App) -> Option<SharedString> {
    Some(match stage? {
        Stage::Waiting => t(cx, "servers.waits"),
        Stage::Idle => t(cx, "servers.idle"),
        _ => t(cx, "servers.works"),
    })
}

fn trouble_words(code: &str, cx: &gpui::App) -> SharedString {
    t(
        cx,
        match code {
            "server_asks" => "servers.asks",
            "server_no_weavr" => "servers.no_weavr",
            "server_too_old" => "servers.too_old",
            "server_no_ssh" => "servers.no_ssh",
            _ => "servers.away",
        },
    )
}

impl Shell {
    fn knows_servers(&self) -> bool {
        self.look.contract >= KNOWS
    }

    /// The service is there, for the first time or again.
    pub fn look_at_servers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.knows_servers() {
            (self.servers.told, self.servers.looks) = (None, None);
            return;
        }
        self.servers.asking = false;
        self.ask_servers(Request::Servers, window, cx);
        // A quiet service tells the window nothing, and a server is not seen by it at all.
        self.servers.looks = Some(cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let alive = this.update_in(cx, |this, window, cx| {
                    let on_page = matches!(this.overlay, Some(Overlay::Settings(Page::Servers)));
                    let any = this.servers.told.as_ref().is_some_and(|told| !told.is_empty());
                    if (any || on_page) && in_front(window) && matches!(this.service, Service::Up) {
                        this.ask_servers(Request::Servers, window, cx);
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        }));
    }

    fn ask_servers(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        if !self.knows_servers() || self.servers.asking {
            return;
        }
        let quiet = matches!(request, Request::Servers);
        self.servers.asking = true;
        self.try_ask(request, window, cx, move |this, reply, _, cx| {
            this.servers.asking = false;
            match reply {
                Ok(Response::Servers { servers }) => {
                    if this.servers.told.as_ref() != Some(&servers) {
                        this.servers.told = Some(servers);
                        cx.notify();
                    }
                }
                Ok(_) => {}
                Err(code) if !quiet => this.say_refusal(&code, cx),
                Err(_) => {}
            }
        });
    }

    pub fn load_servers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.servers.sure, self.servers.starting, self.servers.wrong) = (None, None, false);
        let field = cx.new(|cx| Field::new(t(cx, "servers.name"), t(cx, "servers.name_hint"), "", false, cx));
        self.servers.field = Some(field);
        self.ask_servers(Request::Servers, window, cx);
    }

    /// Enter in the field for a name.
    pub fn servers_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let there = self.servers.field.as_ref().is_some_and(|field| field.read(cx).focus.is_focused(window));
        if key == "enter" && there {
            self.add_server(window, cx);
        }
        key == "enter" && there
    }

    fn add_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.servers.field.clone() else { return };
        let name = field.read(cx).text().trim().to_owned();
        self.servers.wrong = !is_server_name(&name);
        if !self.servers.wrong {
            field.update(cx, |field, cx| field.set("", cx));
            self.ask_servers(Request::ServerSet { name, on: true }, window, cx);
        }
        cx.notify();
    }

    /// Shows it in a tab of the open workspace; one that is shown already is gone to.
    fn show_server(&mut self, name: &str, session: Option<&ServerSession>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = session.and_then(|one| one.view.clone())
            && self.terminals.iter().any(|one| one.id == view)
        {
            self.close_overlay(window, cx);
            return self.go_to(&view, window, cx);
        }
        let Some(open) = &self.open else {
            return self.say(t(cx, "versions.no_workspace"), None, true, cx);
        };
        let request = Request::ServerShow {
            name: name.to_owned(),
            session: session.map(|one| one.id.clone()),
            cwd: Some(open.path.clone()),
            cols: 100,
            rows: 30,
        };
        self.close_overlay(window, cx);
        self.start_with(request, Place::Tab, true, window, cx);
    }

    fn start_on_server(&mut self, tool: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, Some(workspace))) = self.servers.starting.take() else { return };
        let Some(open) = &self.open else {
            return self.say(t(cx, "versions.no_workspace"), None, true, cx);
        };
        let cwd = Some(open.path.clone());
        let request = Request::ServerStart { name, workspace, tool, cwd, cols: 100, rows: 30 };
        self.close_overlay(window, cx);
        self.start_with(request, Place::Tab, true, window, cx);
    }

    // ---- the list ----

    /// Below the workspaces; nothing of it is there without a server.
    pub fn draw_server_parts(&self, cx: &mut Context<Self>) -> Vec<Div> {
        self.servers.told.iter().flatten().map(|server| self.draw_server_part(server, cx)).collect()
    }

    fn draw_server_part(&self, server: &ServerView, cx: &mut Context<Self>) -> Div {
        let t_ = theme(cx);
        let folded = self.servers.folded.contains(&server.name);
        let name = server.name.clone();
        let heading = div().id(SharedString::from(format!("server {name}"))).role(Role::Button);
        let heading = heading
            .aria_label(SharedString::from(name.clone()))
            .debug_selector(|| format!("server {name}"))
            .flex_1()
            .min_w_0()
            .cursor_pointer()
            .child(cut(name.clone()).font_weight(FontWeight::SEMIBOLD))
            .on_click(cx.listener({
                let name = name.clone();
                move |this, _, _, cx| {
                    let before = this.servers.folded.len();
                    this.servers.folded.retain(|one| *one != name);
                    if this.servers.folded.len() == before {
                        this.servers.folded.push(name.clone());
                    }
                    cx.notify();
                }
            }));
        let heading = stop(heading, SharedString::from(format!("server {name}")).into(), cx);
        let words = tf(cx, "servers.new_in", &[("name", &name)]);
        let new = icon_button(SharedString::from(format!("server new {name}")), "plus", words.clone(), cx).tooltip(tip(words));
        let new = new.debug_selector(|| format!("server new {name}")).on_click(cx.listener({
            let name = name.clone();
            move |this, _, window, cx| {
                this.open_settings_page(Page::Servers, window, cx);
                this.servers.starting = Some((name.clone(), None));
                cx.notify();
            }
        }));
        let head = div().h(u(30.)).px(u(8.)).flex().items_center().gap(u(6.)).child(heading);
        let head = head.children(server.here.then_some(new));
        let part = div().mt(u(10.)).pt(u(4.)).border_t_1().border_color(c(t_.line)).child(head);
        if folded {
            return part;
        }
        let says = match &server.trouble {
            Some(code) => Some(trouble_words(code, cx)),
            None if !server.here => Some(t(cx, "servers.coming")),
            None if server.sessions.is_empty() => Some(t(cx, "servers.nothing")),
            None => None,
        };
        let says = says.map(|says| small(cx).px(u(8.)).pb(u(4.)).child(wrap(says)));
        let rows = server.sessions.iter().take(MOST_ROWS).map(|one| self.draw_server_row(&server.name, one, cx));
        let rows: Vec<_> = rows.collect();
        part.children(says).children(rows)
    }

    fn draw_server_row(&self, server: &str, one: &ServerSession, cx: &mut Context<Self>) -> Stateful<Div> {
        let t_ = theme(cx);
        let folder = one.workspace.to_string_lossy();
        let folder = folder.rsplit(['/', '\\']).find(|part| !part.is_empty()).unwrap_or_default();
        let stage = stage_words(one.stage, cx).filter(|_| one.agent.is_some());
        let about = [Some(folder.to_owned()), stage.map(String::from)];
        let about = about.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        let waits = one.agent.is_some() && one.stage == Some(Stage::Waiting);
        let label = SharedString::from(format!("{}, {about}", one.alias));
        let here = one.view.is_some() && one.view == self.current();
        let id = SharedString::from(format!("server row {server} {}", one.id));
        let (of, chosen) = (server.to_owned(), one.clone());
        let row = div()
            .id(id.clone())
            .debug_selector(|| format!("server terminal {}", one.alias))
            .role(Role::Button)
            .aria_label(label)
            .h(u(38.))
            .px(u(8.))
            .flex()
            .items_center()
            .gap(u(8.))
            .rounded(u(4.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(c(t_.text)))
            .cursor_pointer()
            .hover(|d| d.bg(c(t_.select)))
            .when(here, |d| d.bg(c(t_.select)))
            .child(badge_alone(&format!("server {}", one.id), one.agent.as_deref(), cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(cut(one.alias.clone()))
                    .child(small(cx).when(waits, |d| d.text_color(c(t_.warning))).child(cut(about))),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.show_server(&of, Some(&chosen), window, cx)));
        stop(row, id.into(), cx)
    }

    // ---- the page ----

    pub fn draw_servers(&self, cx: &mut Context<Self>) -> Div {
        if !self.knows_servers() {
            return div().child(note(t(cx, "terminals.awake_old"), cx));
        }
        if let Some((name, folder)) = &self.servers.starting {
            return self.draw_start_there(name, folder.as_ref(), cx);
        }
        let page = div().child(note(t(cx, "servers.about"), cx));
        let add = button("server add", t(cx, "servers.add"), Kind::Main, cx)
            .on_click(cx.listener(|this, _, window, cx| this.add_server(window, cx)));
        let field = self.servers.field.as_ref().map(|field| field_box(field, cx).flex_1());
        let wrong = self.servers.wrong.then(|| wrap(t(cx, "servers.wrong_name")).text_color(c(theme(cx).danger)));
        let add = div().my(u(8.)).flex().flex_wrap().items_center().gap(u(8.)).children(field).child(add);
        let rows: Vec<_> = self.servers.told.iter().flatten().map(|server| self.draw_server(server, cx)).collect();
        page.child(add).children(wrong).children(rows)
    }

    fn draw_server(&self, server: &ServerView, cx: &mut Context<Self>) -> Div {
        let named = |what: &str| SharedString::from(format!("{what} {}", server.name));
        let says = match &server.trouble {
            Some(code) => trouble_words(code, cx),
            None if !server.here => t(cx, "servers.coming"),
            None => tf(cx, "servers.here", &[("n", &server.sessions.len().to_string())]),
        };
        let mut presses = Vec::new();
        let name = server.name.clone();
        if self.servers.sure.as_ref() == Some(&server.name) {
            let yes = button(named("server-yes"), t(cx, "servers.out_yes"), Kind::Danger, cx);
            presses.push(yes.on_click(cx.listener(move |this, _, window, cx| {
                if this.steady("servers") {
                    this.servers.sure = None;
                    this.ask_servers(Request::ServerSet { name: name.clone(), on: false }, window, cx);
                }
            })));
            let no = button(named("server-no"), t(cx, "button.cancel"), Kind::Plain, cx);
            presses.push(no.on_click(cx.listener(|this, _, _, cx| {
                this.servers.sure = None;
                cx.notify();
            })));
        } else {
            if server.trouble.is_some() {
                let again = button(named("server-again"), t(cx, "servers.again"), Kind::Plain, cx);
                let name = name.clone();
                presses.push(again.on_click(cx.listener(move |this, _, window, cx| {
                    if this.steady("servers") {
                        this.ask_servers(Request::ServerSet { name: name.clone(), on: true }, window, cx);
                    }
                })));
            }
            let shell = button(named("server-shell"), t(cx, "servers.shell"), Kind::Plain, cx);
            presses.push(shell.on_click(cx.listener({
                let name = name.clone();
                move |this, _, window, cx| {
                    if this.steady("servers") {
                        this.show_server(&name, None, window, cx);
                    }
                }
            })));
            let out = button(named("server-out"), t(cx, "servers.out"), Kind::Plain, cx);
            presses.push(out.on_click(cx.listener(move |this, _, _, cx| {
                if this.steady("servers") {
                    this.servers.sure = Some(name.clone());
                    cx.notify();
                }
            })));
        }
        let words = div().flex_1().min_w(u(170.)).child(cut(server.name.clone()).font_weight(FontWeight::SEMIBOLD));
        let words = words.child(small(cx).child(wrap(says)));
        let row = div().debug_selector(|| format!("server page {}", server.name)).py(u(10.)).flex().flex_wrap().items_center();
        row.gap(u(10.))
            .border_b_1()
            .border_color(c(theme(cx).line))
            .child(words)
            .child(div().flex().flex_wrap().gap(u(6.)).children(presses))
    }

    /// A new terminal there: in which workspace of the server, and with which agent.
    fn draw_start_there(&self, name: &str, folder: Option<&PathBuf>, cx: &mut Context<Self>) -> Div {
        let server = self.servers.told.iter().flatten().find(|one| one.name == name);
        let folders = server.into_iter().flat_map(|one| &one.workspaces);
        let folders = folders.map(|one| (one.display().to_string().into(), Some(one) == folder, one.clone()));
        let folders: Vec<_> = folders.collect();
        let page = div().child(note(tf(cx, "servers.new_in", &[("name", name)]), cx));
        let back = button("server back", t(cx, "button.cancel"), Kind::Plain, cx).on_click(cx.listener(|this, _, _, cx| {
            this.servers.starting = None;
            cx.notify();
        }));
        let back = div().mt(u(14.)).flex().child(back);
        if folders.is_empty() {
            return page.child(note(t(cx, "servers.no_workspace"), cx)).child(back);
        }
        let folders = segments("server folder", folders, cx, |this, folder, _, cx| {
            if let Some((_, chosen)) = &mut this.servers.starting {
                *chosen = Some(folder);
            }
            cx.notify();
        });
        let page = page.child(div().flex().child(folders));
        let Some(_) = folder else { return page.child(back) };
        let shell = button("server start shell", t(cx, "servers.start_shell"), Kind::Plain, cx)
            .on_click(cx.listener(|this, _, window, cx| this.start_on_server(None, window, cx)));
        let agents = weavr_types::Provider::ALL.map(|tool| {
            let id = SharedString::from(format!("server start {}", tool.id()));
            button(id, tool.name(), Kind::Plain, cx)
                .on_click(cx.listener(move |this, _, window, cx| this.start_on_server(Some(tool.id().to_owned()), window, cx)))
        });
        let starts = div().mt(u(14.)).flex().flex_wrap().gap(u(8.)).children(agents).child(shell);
        page.child(starts).child(note(t(cx, "servers.installed_there"), cx)).child(back)
    }

    /// For tests.
    pub fn server_field(&self) -> Option<Entity<Field>> {
        self.servers.field.clone()
    }
}
