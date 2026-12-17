use crate::{State, fence::glyph, native, surface};
use gpui_kit::{assets::IconName as Icon, prelude::*, *};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Command {
    New,
    Map,
    Search,
    Settings,
    Browse,
    Rename,
    Filter,
    Refresh,
    Remove,
    Exit,
    Open,
    Reveal,
    CopyPath,
    MapFolder,
    Divider,
}
use Command::*;
pub const ADD: &[Command] = &[New, Map];
pub const FENCE: &[Command] = &[
    New, Map, Divider, Search, Settings, Divider, Browse, Rename, Filter, Refresh, Divider, Remove,
    Divider, Exit,
];
pub const FILE: &[Command] = &[Open, Reveal, CopyPath, Divider, MapFolder];
pub const TRAY: &[Command] = &[New, Map, Divider, Search, Settings, Divider, Exit];

impl Command {
    fn label(self) -> (&'static str, Icon) {
        match self {
            New => ("新建收纳格", Icon::Plus),
            Map => ("映射文件夹…", Icon::FolderOpen),
            Search => ("全局搜索", Icon::Search),
            Settings => ("设置", Icon::Settings),
            Browse => ("在资源管理器中打开", Icon::ExternalLink),
            Rename => ("重命名格子…", Icon::CaseSensitive),
            Filter => ("筛选当前目录…", Icon::Search),
            Refresh => ("刷新", Icon::RefreshCw),
            Remove => ("移除格子…", Icon::Minus),
            Exit => ("退出 DeskNest", Icon::WindowClose),
            Open => ("打开", Icon::ExternalLink),
            Reveal => ("在资源管理器中显示", Icon::FolderOpen),
            CopyPath => ("复制路径", Icon::Copy),
            MapFolder => ("映射文件夹", Icon::Folder),
            Divider => unreachable!(),
        }
    }
    pub fn run(self, cx: &mut App) {
        match self {
            New => crate::add(None, cx),
            Map => crate::pick(cx),
            Search => crate::panel::show(crate::Mode::Search, cx),
            Settings => crate::panel::show(crate::Mode::Settings, cx),
            Exit => {
                if cx.global::<State>().moving {
                    native::message("正在移动文件，请稍后退出。")
                } else {
                    crate::flush(cx);
                    cx.quit()
                }
            }
            _ => {}
        }
    }
}

const MARGIN: f32 = 10.;
const WIDTH: f32 = 214. + MARGIN * 2.;
const PAD: f32 = 7.;
const ROW: f32 = 32.;
const SEP: f32 = 9.;
type Action = Box<dyn FnOnce(Command, &mut App)>;

struct Menu {
    entries: &'static [Command],
    action: Option<Action>,
    focus: FocusHandle,
    selected: Option<usize>,
}

pub fn dismiss(cx: &mut App) {
    if let Some(w) = cx.global_mut::<State>().menu.take() {
        let _ = w.update(cx, |_, w, _| w.remove_window());
    }
}

// Desktop grids may be shorter than one menu row group or fully collapsed.
// Use an independent GPUI surface so the grid never clips a menu.
pub fn show(
    entries: &'static [Command],
    cx: &mut App,
    action: impl FnOnce(Command, &mut App) + 'static,
) {
    dismiss(cx);
    let height = (PAD + MARGIN) * 2.
        + entries
            .iter()
            .map(|e| if *e == Divider { SEP } else { ROW })
            .sum::<f32>();
    let anchor = native::menu_origin();
    let options = WindowOptions {
        kind: WindowKind::PopUp,
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.), px(0.)),
            size(px(WIDTH), px(height)),
        ))),
        titlebar: None,
        is_resizable: false,
        is_minimizable: false,
        show: false,
        focus: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    cx.open_window(options, move |w, cx| {
        let handle = w.window_handle();
        cx.global_mut::<State>().menu = Some(handle);
        let h = native::hwnd(w);
        w.defer(cx, move |w, cx| {
            native::show_menu(h, anchor, WIDTH, height);
            w.bounds_changed(cx);
        });
        cx.new(|cx| {
            let focus = cx.focus_handle();
            w.focus(&focus, cx);
            cx.observe_window_activation(w, |_, w, _| {
                if !w.is_window_active() {
                    w.remove_window()
                }
            })
            .detach();
            cx.on_release(move |_, cx| {
                let state = cx.global_mut::<State>();
                if state.menu == Some(handle) {
                    state.menu = None
                }
            })
            .detach();
            Menu {
                entries,
                focus,
                selected: None,
                action: Some(Box::new(action)),
            }
        })
    })
    .detach_and_log_err(cx)
}

impl Menu {
    fn choose(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        let cmd = self.entries[i];
        w.remove_window();
        if let Some(action) = self.action.take() {
            cx.defer(move |cx| action(cmd, cx));
        }
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        match e.keystroke.key.as_str() {
            "escape" => w.remove_window(),
            "enter" | "space" => {
                if let Some(i) = self.selected {
                    self.choose(i, w, cx)
                }
            }
            "up" | "down" => {
                let n = self.entries.len();
                let up = e.keystroke.key == "up";
                let mut i = self.selected.unwrap_or(if up { 0 } else { n - 1 });
                loop {
                    i = (i + if up { n - 1 } else { 1 }) % n;
                    if self.entries[i] != Divider {
                        break;
                    }
                }
                self.selected = Some(i);
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}
impl Render for Menu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = cx.global::<State>().layout.dark;
        let highlight = rgba(if dark { 0xffffff18 } else { 0x203b6213 });
        let mut root = div()
            .relative()
            .track_focus(&self.focus)
            .rounded(px(13.))
            .shadow(vec![
                BoxShadow::new(
                    px(0.),
                    px(2.),
                    rgba(if dark { 0x03091677 } else { 0x1826403f }).into(),
                )
                .blur_radius(px(8.)),
            ])
            .size_full()
            .p(px(PAD))
            .flex()
            .flex_col()
            .font_family("Microsoft YaHei UI")
            .text_size(px(13.))
            .text_color(rgb(if dark { 0xeff3fa } else { 0x202b39 }))
            .child(surface::surface(
                rgba(if dark { 0x242b36fc } else { 0xf9fbfefc }),
                19.,
            ))
            .on_key_down(cx.listener(Self::key));
        for (i, &cmd) in self.entries.iter().enumerate() {
            if cmd == Divider {
                root =
                    root.child(div().flex().items_center().h(px(SEP)).px(px(8.)).child(
                        div().h(px(1.)).w_full().bg(rgba(if dark {
                            0xffffff15
                        } else {
                            0x2135501a
                        })),
                    ));
                continue;
            }
            let (title, icon) = cmd.label();
            let danger = cmd == Remove;
            let tint = rgb(if dark { 0xffacaa } else { 0xb43740 });
            root = root.child(
                div()
                    .id(("command", i))
                    .flex()
                    .items_center()
                    .w_full()
                    .h(px(ROW))
                    .px(px(10.))
                    .gap(px(11.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(danger, |s| s.text_color(tint))
                    .when(self.selected == Some(i), |s| s.bg(highlight))
                    .hover(move |s| s.bg(highlight))
                    .on_mouse_move(cx.listener(|s, _, _, cx| {
                        if s.selected.take().is_some() {
                            cx.notify()
                        }
                    }))
                    .on_click(cx.listener(move |s, _, w, cx| s.choose(i, w, cx)))
                    .child(
                        div()
                            .flex()
                            .text_color(if danger {
                                tint
                            } else {
                                rgb(if dark { 0xb4c4d9 } else { 0x596b81 })
                            })
                            .child(glyph(icon, 16.)),
                    )
                    .child(title),
            );
        }
        div().size_full().p(px(MARGIN)).child(root)
    }
}
#[cfg(test)]
pub fn browse(cx: &mut App, keyboard: bool) {
    let handle = cx.global::<State>().menu.unwrap();
    handle
        .update(cx, |_, w, cx| {
            let before = FENCE.iter().take_while(|&&c| c != Browse);
            if !keyboard {
                let y = MARGIN
                    + PAD
                    + ROW / 2.
                    + before
                        .map(|&c| if c == Divider { SEP } else { ROW })
                        .sum::<f32>();
                crate::lifecycle::click(w, cx, point(px(WIDTH / 2.), px(y)));
                return;
            }
            let count = before.filter(|&&c| c != Divider).count() + 1;
            for key in std::iter::repeat_n("down", count).chain(["enter"]) {
                w.dispatch_event(
                    PlatformInput::KeyDown(KeyDownEvent {
                        keystroke: Keystroke::parse(key).unwrap(),
                        is_held: false,
                        prefer_character_input: false,
                    }),
                    cx,
                );
            }
        })
        .unwrap();
}
#[cfg(test)]
pub fn choose(cx: &mut App, cmd: Command) {
    let handle = cx
        .global::<State>()
        .menu
        .unwrap()
        .downcast::<Menu>()
        .unwrap();
    handle
        .update(cx, |s, w, cx| {
            let index = s.entries.iter().position(|&e| e == cmd).unwrap();
            s.choose(index, w, cx)
        })
        .unwrap();
}
