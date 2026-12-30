//! Starts the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AsyncApp, Bounds, DisplayId, PlatformDisplay, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions, point,
    prelude::*, px, size,
};
use weavr_app::at_sign_in::{here, only_the_service};
use weavr_app::door;
use weavr_app::folders;
use weavr_app::link::{Link, serve, start_service};
use weavr_app::program::{BUILD, Program, build_of, told_version};
use weavr_app::skill;
use weavr_app::text_scale::{stands_still, text_scale};
use weavr_app::ui::agents::installed;
use weavr_app::ui::mac;
use weavr_app::ui::shell::{Shell, style_for};
use weavr_app::ui::shut_view;
use weavr_app::ui::style::Assets;
use weavr_app::ui::taskbar::Taskbar;
use weavr_app_model::mac::MAC;
use weavr_app_model::settings::Settings;
use weavr_client::StatePaths;

const APP_ID: &str = "dev.weavr.app";

/// How often the app looks whether an update replaced it and whether Windows' text size changed.
const LOOK_AROUND: Duration = Duration::from_secs(5);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if told_version(std::env::args_os().nth(1).as_deref()) {
        return Ok(());
    }
    let program = Program::this()?;
    let paths = StatePaths::resolve()?;
    if only_the_service(std::env::args_os().nth(1).as_deref()) {
        return Ok(start_service(&paths, program.path())?);
    }
    let folder = std::env::args_os().nth(1).map(PathBuf::from).unwrap_or_default().display().to_string();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    // Before the settings are read: a window that closes may still write them.
    let (knocks, mut knocked) = tokio::sync::mpsc::unbounded_channel();
    let entered = runtime.block_on(door::enter(&paths.root, &folder, &knocks));
    let settings_file = paths.root.join("app.json");
    let settings = Settings::read(&std::fs::read_to_string(&settings_file).unwrap_or_default());
    let door = match entered {
        Ok(Some(door)) => door,
        Ok(None) => return Ok(()),
        Err(shut) => {
            shut_view::tell(&shut, &settings, APP_ID);
            return Err(shut.into());
        }
    };
    // `weavr-app <folder>` opens that project.
    let wanted = folders::project(&folder);
    let root = paths.root.clone();
    let at_sign_in = here(program.path());
    let handle = runtime.handle().clone();
    let (link, ends) = Link::pair();
    let updates = serve(runtime.handle(), paths, ends);
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        cx.set_app_identity(APP_ID, "Weavr");
        cx.set_global(style_for(&settings, cx.window_appearance()));
        mac::menu(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let (place, display_id) = place(&settings, cx);
        let options = WindowOptions {
            window_bounds: Some(place),
            display_id,
            titlebar: Some(TitlebarOptions {
                title: Some("Weavr".into()),
                appears_transparent: true,
                traffic_light_position: mac::lights(),
            }),
            window_min_size: Some(size(px(640.), px(420.))),
            app_id: Some(APP_ID.into()),
            app_owns_titlebar_drag: MAC,
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            // macOS may make a wide window narrower when it first shows it, and leaves it alone after that.
            if let (true, WindowBounds::Windowed(bounds)) = (MAC, place) {
                window.resize(bounds.size);
            }
            let own = settings_file.parent().map(std::path::Path::to_path_buf);
            let shell = cx.new(|cx| Shell::new(link, updates, settings_file, settings, wanted, window, cx));
            shell.update(cx, |shell, _| {
                shell.taskbar = Taskbar::of(window);
                shell.sign_in.here = at_sign_in;
            });
            if let Some(own) = own {
                shell.update(cx, |shell, cx| {
                    shell.open_mods(&own, window, cx);
                    shell.follow_mods(window, cx);
                });
            }
            shell
        });
        cx.spawn(async move |cx| match opened.await {
            Ok(window) => {
                let start = program.clone();
                let door = RefCell::new(Some(door));
                // The new window can come in only once this one has let go.
                let start_again = move || {
                    drop(door.take());
                    let started = start.start().is_ok();
                    if !started {
                        let _in_runtime = handle.enter();
                        door.replace(door::first(&root, &knocks).ok().flatten());
                    }
                    started
                };
                cx.update(|cx| {
                    cx.on_system_notification_response(move |response, cx| {
                        let _ = window.update(cx, |shell, window, cx| shell.on_notification(&response.tag, window, cx));
                    });
                    let weavr = skill::beside(program.path());
                    let _ = window.update(cx, |shell, _, _| {
                        shell.start_again = Some(Rc::new(start_again));
                        let number = weavr_client::number(BUILD).to_owned();
                        shell.count.app = weavr_client::commit(BUILD).map(|_| number);
                        shell.teaching.weavr =
                            weavr.map(|weavr| Arc::new(move |words: &[&str]| skill::run(&weavr, words)) as Arc<_>);
                    });
                });
                cx.spawn(async move |cx| {
                    while let Some(knock) = door::next(&mut knocked).await {
                        let in_front = window.update(cx, |shell, window, cx| {
                            shell.started_again(folders::project(&knock.folder), window, cx);
                        });
                        if in_front.is_ok() {
                            let _ = knock.done.send(());
                        }
                    }
                })
                .detach();
                let icons = cx.background_executor().spawn(async { installed() });
                cx.spawn(async move |cx| {
                    let icons = icons.await;
                    cx.update(|cx| {
                        cx.set_global(icons);
                        cx.refresh_windows();
                    });
                })
                .detach();
                look_around(window, program, cx).await;
            }
            Err(_) => cx.update(|cx| cx.quit()),
        })
        .detach();
        cx.activate(true);
    });
    // The terminals go on in the service; only this window's connections end.
    runtime.shutdown_background();
    Ok(())
}

async fn look_around(window: WindowHandle<Shell>, mut program: Program, cx: &mut AsyncApp) {
    loop {
        match window.update(cx, |_, window, _| window.is_visible()) {
            Err(_) => return,
            Ok(false) => {
                cx.background_executor().timer(LOOK_AROUND).await;
                continue;
            }
            Ok(true) => {}
        }
        let seen = cx.background_executor().spawn(async move {
            let build = program.replaced(build_of);
            (program, build, text_scale(), stands_still())
        });
        let (kept, build, scale, still) = seen.await;
        program = kept;
        let told = window.update(cx, |shell, window, cx| {
            shell.follow_text_scale(scale, window, cx);
            cx.set_reduce_motion(still);
            if let Some(build) = build {
                shell.app_replaced(build, cx);
            }
        });
        if told.is_err() {
            return;
        }
        cx.background_executor().timer(LOOK_AROUND).await;
    }
}

/// Where the window was last time, if that is still on a screen, and on a Mac which one that is.
fn place(settings: &Settings, cx: &App) -> (WindowBounds, Option<DisplayId>) {
    let p = |v: i32| px(v as f32);
    if let Some((left, top, width, height, maximised)) = settings.window {
        let bounds = Bounds::new(point(p(left), p(top)), size(p(width), p(height)));
        let place = if maximised { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) };
        let has = |display: &Rc<dyn PlatformDisplay>| display.bounds().contains(&bounds.center());
        if MAC {
            let is_it = |display: &Rc<dyn PlatformDisplay>| display.uuid().ok().map(|id| id.to_string()) == settings.screen;
            let screen = cx.displays().into_iter().find(is_it).or_else(|| cx.primary_display());
            if let Some(screen) = screen.filter(has) {
                return (place, Some(screen.id()));
            }
        } else if cx.displays().iter().any(has) {
            return (place, None);
        }
    }
    (WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(800.)), cx)), None)
}
