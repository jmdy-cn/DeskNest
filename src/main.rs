#![windows_subsystem = "windows"]
mod confirm;
mod fence;
mod icons;
#[cfg(test)]
mod lifecycle;
mod menu;
mod migration;
mod native;
mod panel;
mod search;
mod shell;
mod startup;
mod store;
mod surface;
use fence::Fence;
use gpui_kit::*;
use native::Event;
use panel::{Mode, Panel};
use std::{collections::HashMap, path::PathBuf, time::Duration};
use store::{BoxSpec, Layout};

struct State {
    layout: Layout,
    host: native::Host,
    fences: HashMap<usize, WeakEntity<Fence>>,
    search: Option<WeakEntity<Panel>>,
    settings: Option<AnyWindowHandle>,
    confirm: Option<WeakEntity<confirm::Confirm>>,
    menu: Option<AnyWindowHandle>,
    token: u32,
    moving: bool,
    migrating: bool,
    save: Option<Task<()>>,
}
impl Global for State {}
fn theme(cx: &mut App) {
    use component::{Theme, ThemeMode};
    Theme::change(
        if cx.global::<State>().layout.dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
}
fn save(cx: &mut App) {
    let timer = cx.background_executor().timer(Duration::from_millis(280));
    let t = cx.spawn(async move |cx| {
        timer.await;
        cx.update(|cx| flush(cx));
    });
    cx.global_mut::<State>().save = Some(t);
}
fn flush(cx: &App) {
    if let Err(e) = cx.global::<State>().layout.save() {
        native::message(&format!("配置未保存\n{e:#}"))
    }
}
fn add(path: Option<PathBuf>, cx: &mut App) {
    if cx.global::<State>().migrating {
        native::message("收纳位置正在迁移，请稍后新建。");
        return;
    }
    let mut next = cx.global::<State>().layout.clone();
    match next.add(path) {
        Ok(b) => {
            if let Err(e) = next.save() {
                if b.mapping.is_none() {
                    let _ = std::fs::remove_dir(next.root(&b));
                }
                native::message(&format!("未能保存新格子\n{e:#}"));
                return;
            }
            cx.global_mut::<State>().layout = next;
            show(b, cx)
        }
        Err(e) => native::message(&format!("无法创建格子\n{e:#}")),
    }
}
fn show(b: BoxSpec, cx: &mut App) {
    let bounds = Bounds::new(point(px(80.), px(80.)), size(px(b.width), px(b.height)));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_background: WindowBackgroundAppearance::Transparent,
        titlebar: Some(TitlebarOptions {
            title: Some(format!("DeskNest · {}", b.name).into()),
            appears_transparent: true,
            ..Default::default()
        }),
        focus: false,
        // MA_NOACTIVATE keeps wheel input below GPUI's high-rate threshold
        // on many mice. Let the display clock pace dirty frames even then.
        inactive_frame_interval: None,
        show: false,
        is_minimizable: false,
        window_min_size: Some(size(px(280.), px(46.))),
        ..Default::default()
    };
    let task = cx.open_window(options, move |win, cx| {
        let h = native::hwnd(win);
        native::decorate(h);
        let spec = b.clone();
        let view = cx.new(|cx| Fence::new(b, h, win, cx));
        cx.global_mut::<State>().fences.insert(h, view.downgrade());
        win.on_window_should_close(cx, |_, _| false);
        win.defer(cx, move |w, cx| {
            native::place(h, &spec);
            w.bounds_changed(cx)
        });
        view
    });
    cx.spawn(async move |_| {
        if let Err(e) = task.await {
            native::message(&format!("窗口创建失败\n{e:#}"))
        }
    })
    .detach();
}
fn pick(cx: &mut App) {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        directories: true,
        files: false,
        multiple: false,
        prompt: Some("映射到桌面".into()),
    });
    cx.spawn(async move |cx| match paths.await {
        Ok(Ok(Some(mut paths))) => {
            if let Some(p) = paths.pop() {
                cx.update(|cx| add(Some(p), cx))
            }
        }
        Ok(Err(e)) => native::message(&format!("{e:#}")),
        _ => {}
    })
    .detach();
}
fn dispatch(ev: Event, cx: &mut App) {
    match ev {
        Event::Notice(text) => confirm::notice(text, cx),
        Event::Settings => panel::show(Mode::Settings, cx),
        Event::Search => panel::show(Mode::Search, cx),
        Event::Tray => menu::show(menu::TRAY, cx, menu::Command::run),
        Event::Dismiss => menu::dismiss(cx),
        Event::HoverChanged(h) => {
            if let Some(view) = cx.global::<State>().fences.get(&h).cloned() {
                let _ = view.update(cx, |_, cx| cx.notify());
            }
        }
        Event::Anchor => {
            let state = cx.global_mut::<State>();
            state
                .host
                .anchor(&state.fences.keys().copied().collect::<Vec<_>>());
        }
        Event::Display => {
            for f in cx.global::<State>().fences.clone().values() {
                let _ = f.update(cx, |f, cx| f.sync_frame(cx));
            }
        }
        Event::Drop(n, p) => {
            if let Some(f) = cx.global::<State>().fences.get(&n).cloned() {
                let _ = f.update(cx, |f, cx| f.receive(vec![p], cx));
            }
        }
        Event::Results(id, items) => {
            if let Some(view) = cx.global::<State>().search.clone() {
                let _ = view.update(cx, |v, cx| v.results(id, items, cx));
            }
        }
    }
}
fn run() -> anyhow::Result<()> {
    use windows::{
        Win32::{Foundation::*, System::Threading::*},
        core::w,
    };
    let _mutex = unsafe {
        let mutex_name = if cfg!(test) {
            w!("Local\\DeskNest.LifecycleTest")
        } else {
            w!("Local\\DeskNest.v1")
        };
        let m = CreateMutexW(None, false, mutex_name)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            native::activate_existing();
            return Ok(());
        }
        m
    };
    let layout = Layout::load()?;
    application()
        .with_quit_mode(QuitMode::Explicit)
        .with_assets(assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            surface::init(cx);
            let (tx, rx) = async_channel::bounded(64);
            let host = match native::Host::new(tx) {
                Ok(h) => h,
                Err(e) => {
                    native::startup_error(&format!("{e:#}"));
                    cx.quit();
                    return;
                }
            };
            let boxes = layout.boxes.clone();
            cx.set_global(State {
                layout,
                host,
                fences: HashMap::new(),
                search: None,
                settings: None,
                confirm: None,
                menu: None,
                token: 0,
                moving: false,
                migrating: false,
                save: None,
            });
            theme(cx);
            #[cfg(test)]
            lifecycle::drive(cx);
            cx.on_app_quit(|cx| {
                if cx.global::<State>().save.is_some() {
                    flush(cx)
                }
                async {}
            })
            .detach();
            cx.spawn(async move |cx| {
                while let Ok(ev) = rx.recv().await {
                    cx.update(|cx| dispatch(ev, cx));
                }
            })
            .detach();
            for b in boxes {
                show(b, cx)
            }
            if cx.global::<State>().layout.boxes.is_empty()
                && !std::env::args().any(|a| a == "--settings")
            {
                panel::show(Mode::Settings, cx)
            }
            if std::env::args().any(|a| a == "--search") {
                panel::show(Mode::Search, cx)
            }
            if std::env::args().any(|a| a == "--settings") {
                panel::show(Mode::Settings, cx)
            }
        });
    Ok(())
}
fn main() {
    std::panic::set_hook(Box::new(|e| {
        use std::sync::atomic::{AtomicBool, Ordering};
        static LOGGED: AtomicBool = AtomicBool::new(false);
        if !LOGGED.swap(true, Ordering::Relaxed) {
            let _ = std::fs::write(store::home().join("crash.log"), e.to_string());
        }
    }));
    if let Err(e) = run() {
        native::startup_error(&format!("DeskNest 启动失败\n{e:#}"))
    }
}
