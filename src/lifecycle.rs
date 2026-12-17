use super::{Layout, State, confirm, menu, native, store};
use gpui_kit::App;
use std::{env, fs, os::windows::fs::OpenOptionsExt, time::Duration};

// A separate process isolates the Win32 event loop, singleton and filesystem.
#[test]
#[ignore = "requires an interactive Windows desktop"]
fn removal_lifecycle() {
    launch("removal")
}

#[test]
#[ignore = "opens an isolated folder in Windows Explorer"]
fn explorer_lifecycle() {
    launch("explorer")
}

#[test]
#[ignore = "requires an interactive Windows desktop"]
fn hover_lifecycle() {
    launch("hover")
}

#[test]
#[ignore = "requires an interactive Windows desktop"]
fn scroll_lifecycle() {
    launch("scroll")
}

fn launch(scenario: &str) {
    static DESKTOP: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = DESKTOP.lock().unwrap();
    let tmp = env::temp_dir().join(format!("DeskNest-lifecycle-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let mut child = std::process::Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "lifecycle::desktop_child",
            "--ignored",
            "--nocapture",
        ])
        .env("DN_SCENARIO", scenario)
        .env("DESKNEST_HOME", &tmp)
        .env("DN_LIFECYCLE", std::process::id().to_string())
        .spawn()
        .unwrap();
    for _ in 0..900 {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(
                status.success() && tmp.join("passed").exists(),
                "see {}",
                tmp.display()
            );
            fs::remove_dir_all(tmp).unwrap();
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    panic!("desktop test timed out");
}

#[test]
#[ignore = "child process for desktop tests"]
fn desktop_child() {
    let Ok(pid) = env::var("DN_LIFECYCLE") else {
        return;
    };
    let home = env::temp_dir().join(format!(
        "DeskNest-lifecycle-{}",
        pid.parse::<u32>().unwrap()
    ));
    assert_eq!(store::home(), home);
    assert!(fs::read_dir(&home).unwrap().next().is_none());
    let mut layout = Layout::load().unwrap();
    fs::create_dir(home.join("mapped")).unwrap();
    layout.add(Some(home.join("mapped"))).unwrap();
    for b in &layout.boxes {
        fs::write(layout.root(b).join("marker.txt"), b.name.as_bytes()).unwrap();
    }
    if env::var("DN_SCENARIO").as_deref() == Ok("scroll") {
        layout.dark = false;
        let dir = layout.root(&layout.boxes[0]);
        for i in 0..500 {
            fs::write(dir.join(format!("row{i}.txt")), b"x").unwrap();
        }
    }
    layout.save().unwrap();
    super::run().unwrap()
}

pub fn click(w: &mut gpui_kit::Window, cx: &mut App, position: gpui_kit::Point<gpui_kit::Pixels>) {
    use gpui_kit::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
    w.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            ..Default::default()
        }),
        cx,
    );
    w.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position,
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
    w.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position,
            click_count: 1,
            ..Default::default()
        }),
        cx,
    );
}

pub fn drive(cx: &mut App) {
    let original = cx.global::<State>().layout.clone();
    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        let wait = || executor.timer(Duration::from_millis(360));
        wait().await;
        if env::var("DN_SCENARIO").unwrap() == "scroll" {
            use gpui_kit::{
                MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput,
                ScrollDelta, ScrollEvent, TouchPhase, point, px,
            };
            let view = cx.update(|cx| {
                cx.windows()
                    .into_iter()
                    .filter_map(|h| h.downcast::<super::Fence>())
                    .find(|v| {
                        v.read_with(cx, |v, _| v.id == original.boxes[0].id)
                            .unwrap()
                    })
                    .unwrap()
            });
            let scroll = cx.update(|cx| view.read_with(cx, |v, _| v.scroll.clone()).unwrap());
            let bounds = scroll.0.borrow().base_handle.bounds();
            let from = point(bounds.right() - px(3.), bounds.top() + px(10.));
            let to = point(from.x, bounds.bottom() - px(26.));
            assert!(scroll.is_scrollable());
            cx.update(|cx| {
                view.update(cx, |_, w, cx| {
                    native::pointer_event(native::hwnd(w), true);
                    w.dispatch_event(
                        PlatformInput::MouseMove(MouseMoveEvent {
                            position: from,
                            ..Default::default()
                        }),
                        cx,
                    );
                    w.dispatch_event(
                        PlatformInput::MouseDown(MouseDownEvent {
                            position: from,
                            button: MouseButton::Left,
                            click_count: 1,
                            ..Default::default()
                        }),
                        cx,
                    );
                })
                .unwrap()
            });
            wait().await;
            cx.update(|cx| {
                view.update(cx, |_, w, cx| {
                    w.dispatch_event(
                        PlatformInput::MouseMove(MouseMoveEvent {
                            position: to,
                            pressed_button: Some(MouseButton::Left),
                            ..Default::default()
                        }),
                        cx,
                    );
                    w.dispatch_event(
                        PlatformInput::MouseUp(MouseUpEvent {
                            position: to,
                            button: MouseButton::Left,
                            click_count: 1,
                            ..Default::default()
                        }),
                        cx,
                    );
                    assert!(!cx.has_active_drag());
                })
                .unwrap()
            });
            wait().await;
            let offset = || scroll.0.borrow().base_handle.offset().y;
            let dragged = offset();
            eprintln!("bounds {bounds:?}, dragged {dragged:?}");
            assert!(dragged < -bounds.size.height * 10.);
            cx.update(|cx| {
                view.update(cx, |_, w, cx| {
                    w.dispatch_event(
                        PlatformInput::Scroll(ScrollEvent {
                            position: bounds.center(),
                            delta: ScrollDelta::Lines(point(0., 3.)),
                            touch_phase: TouchPhase::Moved,
                            ..Default::default()
                        }),
                        cx,
                    );
                })
                .unwrap()
            });
            wait().await;
            assert!(offset() > dragged);
            cx.update(|cx| {
                assert_eq!(view.read_with(cx, |v, _| v.snapshot().3).unwrap(), 1);
                cx.global_mut::<State>().layout.icon = 52;
                cx.global_mut::<State>().layout.dark = true;
                super::theme(cx);
                cx.refresh_windows();
            });
            wait().await;
            cx.update(|cx| {
                view.update(cx, |v, w, cx| {
                    assert_eq!(
                        v.icon_pixels,
                        super::icons::physical_size(52, w.scale_factor())
                    );
                    assert_eq!(v.snapshot().3, 1);
                    v.filter("marker.txt".into(), cx);
                })
                .unwrap()
            });
            wait().await;
            cx.update(|cx| {
                view.read_with(cx, |v, _| {
                    assert_eq!(v.snapshot().1, 1);
                    assert_eq!(v.scroll.0.borrow().base_handle.offset().y, px(0.));
                    assert!(!v.scroll.is_scrollable());
                })
                .unwrap();
                fs::write(store::home().join("passed"), b"ok").unwrap();
                cx.quit()
            });
            return;
        }
        if env::var("DN_SCENARIO").unwrap() == "hover" {
            use gpui_kit::{MouseMoveEvent, PlatformInput, point, px};
            let mut grids = cx.update(|cx| {
                cx.windows()
                    .into_iter()
                    .filter_map(|h| {
                        let fence = h.downcast::<super::Fence>()?;
                        let hwnd = h.update(cx, |_, w, _| native::hwnd(w)).unwrap();
                        Some((hwnd, fence))
                    })
                    .collect::<Vec<_>>()
            });
            assert_eq!(grids.len(), 2);
            let check = |cx: &App,
                         windows: &[(usize, gpui_kit::WindowHandle<super::Fence>)],
                         expected: Option<usize>| {
                for (id, view) in windows {
                    assert_eq!(
                        view.read_with(cx, |v, _| v.hover_rendered).unwrap(),
                        Some(Some(*id) == expected)
                    );
                }
            };
            for _ in 0..12 {
                let (id, view) = grids[0];
                cx.update(|cx| {
                    native::pointer_event(id, true);
                    view.update(cx, |_, w, cx| {
                        w.dispatch_event(
                            PlatformInput::MouseMove(MouseMoveEvent {
                                position: point(px(52.), px(109.)),
                                ..Default::default()
                            }),
                            cx,
                        );
                    })
                    .unwrap();
                    native::pointer_event(grids[1].0, false);
                });
                executor.timer(Duration::from_millis(120)).await;
                cx.update(|cx| check(cx, &grids, Some(id)));
                grids.reverse();
            }
            cx.update(|_| native::pointer_event(grids[1].0, false));
            wait().await;
            cx.update(|cx| {
                check(cx, &grids, None);
                assert!(!cx.has_active_drag());
                fs::write(store::home().join("passed"), b"ok").unwrap();
                cx.quit()
            });
            return;
        }
        if env::var("DN_SCENARIO").unwrap() == "explorer" {
            use crate::shell::{self, Action};
            let ui = std::thread::current().id();
            assert!(!native::tray_ready());
            let (tx, rx) = std::sync::mpsc::channel();
            shell::REPORT.set(tx).unwrap();
            let expect = async |action, path: std::path::PathBuf, success| {
                for _ in 0..60 {
                    if let Ok((actual, target, worker, ok)) = rx.try_recv() {
                        assert_ne!(worker, ui);
                        assert_eq!((actual, &target, ok), (action, &path, success));
                        eprintln!("{actual:?} {target:?} success={ok}");
                        return;
                    }
                    executor.timer(Duration::from_millis(100)).await;
                }
                panic!("No shell result for {path:?}");
            };
            for b in &original.boxes {
                let id = b.id;
                cx.update(|cx| {
                    let handle = cx
                        .windows()
                        .into_iter()
                        .find(|h| {
                            h.downcast::<super::Fence>()
                                .is_some_and(|h| h.read_with(cx, |s, _| s.id == id).unwrap())
                        })
                        .unwrap();
                    handle
                        .update(cx, |_, w, cx| {
                            let pos = gpui_kit::point(
                                w.viewport_size().width - gpui_kit::px(24.),
                                gpui_kit::px(22.),
                            );
                            click(w, cx, pos);
                        })
                        .unwrap();
                });
                wait().await;
                cx.update(|cx| {
                    native::send(native::Event::Anchor);
                    menu::browse(cx, id == 1);
                });
                expect(Action::Open, original.root(b), true).await;
                // Explorer takes foreground asynchronously. Wait before opening
                // another popup, which intentionally dismisses on focus loss.
                executor.timer(Duration::from_secs(2)).await;
            }
            let marker = store::home().join("mapped/marker.txt");
            cx.update(|_| shell::reveal(&marker));
            expect(Action::Reveal, marker, true).await;
            wait().await;
            let missing = store::home().join("does not exist");
            cx.update(|_| shell::open(&missing));
            expect(Action::Open, missing, false).await;
            wait().await;
            cx.update(|cx| {
                let extra: Vec<_> = cx
                    .windows()
                    .into_iter()
                    .filter(|h| h.downcast::<super::Fence>().is_none())
                    .collect();
                assert_eq!(extra.len(), 1);
                extra[0].update(cx, |_, w, _| w.remove_window()).unwrap();
            });
            wait().await;
            cx.update(|cx| {
                assert_eq!(cx.windows().len(), 2);
                assert_eq!(cx.global::<State>().fences.len(), 2);
                assert!(native::tray_ready());
                super::panel::show(super::Mode::Settings, cx);
            });
            wait().await;
            cx.update(|cx| {
                assert_eq!(cx.windows().len(), 3);
                fs::write(store::home().join("passed"), b"ok").unwrap();
                cx.quit()
            });
            return;
        }
        for (id, accept, block_save, remaining) in [
            (2, false, false, 2),
            (2, true, true, 2),
            (2, true, false, 1),
            (1, true, false, 0),
        ] {
            eprintln!("remove {id} accept={accept} lock={block_save}");
            cx.update(|cx| {
                let view = cx
                    .global::<State>()
                    .fences
                    .values()
                    .find(|v| v.read_with(cx, |s, _| s.id == id).unwrap())
                    .unwrap()
                    .clone();
                view.update(cx, |s, cx| s.menu(cx)).unwrap();
            });
            wait().await;
            cx.update(|cx| menu::choose(cx, menu::Command::Remove));
            wait().await;
            let lock = block_save.then(|| {
                fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1)
                    .open(store::home().join("layout.json"))
                    .unwrap()
            });
            cx.update(|cx| confirm::respond(cx, "移除格子", accept));
            wait().await;
            drop(lock);
            cx.update(|cx| {
                let state = cx.global::<State>();
                assert_eq!(state.fences.len(), remaining);
                assert_eq!(state.layout.boxes.len(), remaining);
                let extra: Vec<_> = cx
                    .windows()
                    .into_iter()
                    .filter(|w| w.downcast::<super::Fence>().is_none())
                    .collect();
                assert_eq!(extra.len(), usize::from(block_save || remaining == 0));
                if block_save {
                    extra[0].update(cx, |_, w, _| w.remove_window()).unwrap();
                }
                let disk = Layout::load().unwrap();
                assert_eq!(disk.boxes.len(), remaining);
                if remaining == 1 {
                    assert_eq!(disk.boxes[0].id, 1);
                }
                for b in &original.boxes {
                    assert_eq!(
                        fs::read(original.root(b).join("marker.txt")).unwrap(),
                        b.name.as_bytes()
                    );
                }
            });
        }
        cx.update(|cx| {
            let settings = cx.global::<State>().settings.unwrap();
            settings.update(cx, |_, w, _| w.remove_window()).unwrap();
        });
        wait().await;
        cx.update(|cx| assert!(cx.windows().is_empty()));
        native::send(native::Event::Tray);
        wait().await;
        cx.update(|cx| menu::choose(cx, menu::Command::New));
        wait().await;
        cx.update(|cx| {
            assert_eq!(cx.global::<State>().fences.len(), 1);
            assert_eq!(Layout::load().unwrap().boxes[0].id, 3);
        });
        let source = store::home().join("move.txt");
        fs::write(&source, b"move test").unwrap();
        let layout = Layout::load().unwrap();
        let target = layout.root(&layout.boxes[0]).join("move.txt");
        for accept in [false, true] {
            cx.update(|cx| {
                let fence = cx.global::<State>().fences.values().next().unwrap().clone();
                fence
                    .update(cx, |s, cx| s.receive(vec![source.clone()], cx))
                    .unwrap();
            });
            wait().await;
            cx.update(|cx| confirm::respond(cx, "移动文件", accept));
            wait().await;
            assert_eq!(source.exists(), !accept);
            assert_eq!(target.exists(), accept);
        }
        assert_eq!(fs::read(&target).unwrap(), b"move test");
        let lock_layout = || {
            fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(store::home().join("layout.json"))
                .unwrap()
        };
        let dismiss_notice = |cx: &mut App| {
            let notices: Vec<_> = cx
                .windows()
                .into_iter()
                .filter(|w| w.downcast::<super::Fence>().is_none())
                .collect();
            assert_eq!(notices.len(), 1);
            notices[0].update(cx, |_, w, _| w.remove_window()).unwrap();
        };
        eprintln!("locked layout on add");
        let lock = lock_layout();
        cx.update(|cx| super::add(None, cx));
        wait().await;
        drop(lock);
        cx.update(|cx| {
            assert_eq!(cx.global::<State>().layout.next, 4);
            assert_eq!(cx.global::<State>().fences.len(), 1);
            assert!(!store::home().join("Storage/4").exists());
            dismiss_notice(cx);
        });
        for (name, yes, fail) in [
            ("cancel", false, false),
            ("locked", true, true),
            ("new", true, false),
        ] {
            eprintln!("migration {name}");
            let dest = store::home().join(name);
            fs::create_dir(&dest).unwrap();
            cx.update(|cx| super::migration::ask(dest.clone(), cx));
            wait().await;
            let lock = fail.then(lock_layout);
            cx.update(|cx| confirm::respond(cx, "迁移收纳位置", yes));
            for _ in 0..24 {
                wait().await;
                if !cx.update(|cx| cx.global::<State>().moving) {
                    break;
                }
            }
            drop(lock);
            wait().await;
            let success = yes && !fail;
            cx.update(|cx| {
                assert!(!cx.global::<State>().moving);
                if yes {
                    dismiss_notice(cx);
                }
                assert_eq!(cx.global::<State>().layout.storage.is_some(), success);
            });
            let disk = Layout::load().unwrap();
            assert_eq!(disk.storage.is_some(), success);
            assert_eq!(target.exists(), !success);
            assert_eq!(dest.join("3/move.txt").exists(), yes);
            assert_eq!(
                fs::read(disk.root(&disk.boxes[0]).join("move.txt")).unwrap(),
                b"move test"
            );
            if success {
                let bak: Layout =
                    serde_json::from_slice(&fs::read(store::home().join("layout.bak")).unwrap())
                        .unwrap();
                assert_eq!(bak.storage, disk.storage);
            }
        }
        let current = store::home().join("new/3");
        let fence = cx.update(|cx| cx.global::<State>().fences.values().next().unwrap().clone());
        for i in 0..128 {
            fs::write(current.join(format!("变化-{i:03}.txt")), b"").unwrap();
        }
        for i in 0..32 {
            fs::remove_file(current.join(format!("变化-{i:03}.txt"))).unwrap();
        }
        fs::rename(current.join("变化-127.txt"), current.join("一份合同.TXT")).unwrap();
        wait().await;
        wait().await;
        let snapshot = |cx: &App| fence.read_with(cx, |f, _| f.snapshot()).unwrap();
        cx.update(|cx| {
            let (dir, n, watch, _) = snapshot(cx);
            assert_eq!(dir, current);
            assert!(watch);
            assert_eq!(n, 97);
            fence
                .update(cx, |s, cx| s.filter("合同.txt".into(), cx))
                .unwrap();
        });
        wait().await;
        cx.update(|cx| assert_eq!(snapshot(cx).1, 1));
        cx.update(|cx| {
            fence
                .update(cx, |s, cx| s.filter(String::new(), cx))
                .unwrap()
        });
        wait().await;
        for _ in 0..8 {
            cx.update(|cx| {
                fence.update(cx, |s, cx| s.toggle_fold(cx)).unwrap();
                assert_eq!(snapshot(cx), (current.clone(), 0, false, 0));
            });
            executor.timer(Duration::from_millis(100)).await;
            cx.update(|cx| fence.update(cx, |s, cx| s.toggle_fold(cx)).unwrap());
            executor.timer(Duration::from_millis(170)).await;
        }
        wait().await;
        cx.update(|cx| assert_eq!(snapshot(cx).1, 97));
        for n in 1..=15 {
            cx.update(|cx| {
                super::panel::show(
                    if n % 2 == 0 {
                        super::Mode::Search
                    } else {
                        super::Mode::Settings
                    },
                    cx,
                )
            });
            executor.timer(Duration::from_millis(230)).await;
            cx.update(dismiss_notice);
            executor.timer(Duration::from_millis(120)).await;
            cx.update(|cx| assert_eq!(cx.windows().len(), 1));
            if n % 5 == 0 {
                use windows::Win32::System::Threading::*;
                let mut count = 0;
                unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count).unwrap() };
                eprintln!("round {n} handles {count}");
            }
        }
        cx.update(|cx| super::add(None, cx));
        wait().await;
        assert!(store::home().join("new/4").is_dir());
        assert_eq!(Layout::load().unwrap().boxes.len(), 2);
        cx.update(|cx| {
            fs::write(store::home().join("passed"), b"ok").unwrap();
            cx.quit()
        });
    })
    .detach();
}
