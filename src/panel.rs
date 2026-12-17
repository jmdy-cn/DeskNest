use super::*;
use crate::{fence::glyph, store::Item};
use gpui_kit::{
    assets::IconName as Glyph,
    component::{
        button::*,
        input::{Input, InputEvent, InputState},
        switch::Switch,
    },
    prelude::*,
};

pub enum Mode {
    Settings,
    Search,
    Rename(WeakEntity<Fence>, String),
    Filter(WeakEntity<Fence>, String),
}
pub struct Panel {
    mode: Mode,
    input: Option<Entity<InputState>>,
    items: Vec<Item>,
    token: u32,
    status: String,
    query: Option<Task<()>>,
    handle: AnyWindowHandle,
}
pub fn show(mode: Mode, cx: &mut App) {
    let app = cx.global::<State>();
    let existing = match mode {
        Mode::Settings => app.settings,
        Mode::Search => app
            .search
            .as_ref()
            .and_then(|s| s.read_with(cx, |v, _| v.handle).ok()),
        _ => None,
    };
    if let Some(h) = existing
        && h.update(cx, |_, w, _| w.activate_window()).is_ok()
    {
        return;
    }
    let (title, x, y) = match mode {
        Mode::Settings => ("DeskNest  ·  设置", 490., 588.),
        Mode::Search => ("DeskNest  ·  全局搜索", 600., 486.),
        Mode::Rename(..) => ("重命名格子", 380., 150.),
        Mode::Filter(..) => ("筛选当前目录", 380., 150.),
    };
    let sz = size(px(x), px(y));
    let opts = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, sz, cx))),
        is_resizable: false,
        ..Default::default()
    };
    gpui_kit::open_window(opts, cx, move |w, cx| cx.new(|cx| Panel::new(mode, w, cx)))
        .detach_and_log_err(cx);
}
pub fn style_titlebar<T: 'static>(w: &Window, cx: &mut Context<T>) {
    native::style_caption(w, cx.global::<State>().layout.dark);
    cx.observe_global_in::<component::Theme>(w, |_, w, cx| {
        native::style_caption(w, cx.global::<State>().layout.dark)
    })
    .detach();
}
impl Panel {
    fn new(mode: Mode, w: &mut Window, cx: &mut Context<Self>) -> Self {
        style_titlebar(w, cx);
        let handle = w.window_handle();
        let input = match &mode {
            Mode::Settings => {
                cx.global_mut::<State>().settings = Some(handle);
                None
            }
            _ => {
                let (text, hint) = match &mode {
                    Mode::Rename(_, s) => (s.clone(), "格子名称"),
                    Mode::Filter(_, s) => (s.clone(), "输入名称，清空可取消筛选"),
                    _ => {
                        cx.global_mut::<State>().search = Some(cx.weak_entity());
                        (String::new(), "搜索文件名、文件夹或完整路径")
                    }
                };
                let field =
                    cx.new(|cx| InputState::new(w, cx).placeholder(hint).default_value(text));
                cx.subscribe_in(&field, w, |s, _, e: &InputEvent, w, cx| match e {
                    InputEvent::Change if matches!(s.mode, Mode::Search) => s.find(cx),
                    InputEvent::PressEnter { .. } => s.submit(w, cx),
                    _ => (),
                })
                .detach();
                field.update(cx, |f, cx| f.focus(w, cx));
                Some(field)
            }
        };
        Self {
            mode,
            input,
            items: vec![],
            status: "使用 Everything 搜索 · 最多显示 200 项".into(),
            token: 0,
            handle,
            query: None,
        }
    }
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let q = self
            .input
            .as_ref()
            .unwrap()
            .read(cx)
            .value()
            .trim()
            .to_owned();
        match &self.mode {
            Mode::Rename(view, _) => {
                if q.is_empty() {
                    return;
                }
                let _ = view.update(cx, |s, cx| {
                    s.edit(cx, |b| b.name = q);
                    cx.notify()
                });
            }
            Mode::Filter(view, _) => {
                let _ = view.update(cx, |s, cx| s.filter(q, cx));
            }
            Mode::Search => {
                self.find(cx);
                return;
            }
            _ => return,
        }
        w.remove_window()
    }
    fn find(&mut self, cx: &mut Context<Self>) {
        let q = self
            .input
            .as_ref()
            .unwrap()
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let app = cx.global_mut::<State>();
        app.token = app.token.wrapping_add(1);
        self.token = app.token;
        let token = self.token;
        let host = app.host.id;
        self.items.clear();
        self.query = None;
        cx.notify();
        if q.is_empty() {
            self.status = "使用 Everything 搜索 · 最多显示 200 项".into();
            return;
        }
        self.status = "正在搜索…".into();
        self.query = Some(cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(220))
                .await;
            let result = cx
                .background_executor()
                .spawn(async move { search::request(host, token, &q) })
                .await;
            if result.is_ok() {
                cx.background_executor().timer(Duration::from_secs(4)).await;
            }
            let _ = weak.update(cx, |s, cx| {
                if token == s.token && s.status == "正在搜索…" {
                    s.status = result
                        .err()
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "查询超时，请按回车重试".into());
                    cx.notify()
                }
            });
        }));
    }
    pub fn results(&mut self, id: u32, items: Vec<Item>, cx: &mut Context<Self>) {
        if self.token == id && id != 0 {
            self.status = format!("{} 项结果  ·  Everything", items.len());
            self.items = items;
            cx.notify()
        }
    }
    fn change(&mut self, i: usize, value: usize, cx: &mut Context<Self>) {
        let l = &mut cx.global_mut::<State>().layout;
        match i {
            1 => {
                l.dark = value == 1;
                theme(cx)
            }
            2 => l.opacity = value as u8,
            3 => l.icon = value as u8,
            4 => l.gap = value as u8,
            5 => {
                l.cache = value;
                for f in cx.global::<State>().fences.clone().values() {
                    let _ = f.update(cx, |v, cx| v.clear(cx));
                }
            }
            6 => {
                confirm::ask(
                    "重置布局",
                    "将所有格子恢复为默认位置和尺寸？文件和映射关系保持不变。".into(),
                    cx,
                    |cx| {
                        let fences = cx.global::<State>().fences.clone();
                        let l = &mut cx.global_mut::<State>().layout;
                        for i in 0..l.boxes.len() {
                            let (x, y) = native::initial_position(&l.boxes[..i]);
                            let b = &mut l.boxes[i];
                            b.x = x;
                            b.y = y;
                            b.width = 394.;
                            b.height = 318.;
                        }
                        save(cx);
                        for f in fences.values() {
                            let _ = f.update(cx, |f, cx| f.sync_frame(cx));
                        }
                    },
                );
                return;
            }
            _ => (),
        }
        save(cx);
        cx.refresh_windows();
        cx.notify()
    }
    fn confirm_startup(old: String, cx: &mut App) {
        let Ok(exe) = std::env::current_exe() else {
            native::message("无法获取当前程序路径。");
            return;
        };
        let detail = format!(
            "下次登录 Windows 时启动当前程序？\n\n原自启路径\n{old}\n\n当前程序\n{}\n\n只修改自启项，保留两份程序和收纳文件。",
            exe.display()
        );
        confirm::ask("改用当前程序", detail, cx, move |cx| {
            if let Err(e) = startup::use_current(&old) {
                native::message(&format!("更新失败\n{e:#}"))
            }
            cx.refresh_windows();
        });
    }
    fn settings(&self, cx: &mut Context<Self>) -> Div {
        let l = &cx.global::<State>().layout;
        let dark = l.dark;
        let rows: [(&str, usize, &[usize]); 5] = [
            ("外观", dark as usize, &[0, 1]),
            ("格子不透明度", l.opacity as usize, &[64, 76, 86, 94, 100]),
            ("图标大小 · px", l.icon as usize, &[28, 36, 44, 52]),
            ("图标间距 · px", l.gap as usize, &[6, 12, 18]),
            ("每格图标缓存", l.cache, &[64, 128, 256]),
        ];
        let mut body = div().flex().flex_col().gap(px(4.)).child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .mb_3()
                .text_size(px(21.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(surface::mark(30., cx))
                .child("DeskNest"),
        );
        let line = |label: &'static str| {
            div()
                .flex()
                .h(px(44.))
                .items_center()
                .justify_between()
                .child(label)
        };
        let registered = startup::registration();
        let mut row = div().flex().items_center().gap_2().h(px(52.));
        if let Ok(startup::Registration::Other(previous)) = &registered {
            let previous = previous.clone();
            let summary = div()
                .flex_1()
                .min_w_0()
                .child("开机自启 · 另一份 DeskNest")
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .opacity(0.7)
                        .child(previous.trim_matches('"').to_owned()),
                );
            let switch = Button::new("startup-here")
                .label("改用当前程序")
                .on_click(move |_, _, cx| Self::confirm_startup(previous.clone(), cx));
            row = row.child(summary).child(switch);
        } else {
            row = row.child(div().flex_1().child(if registered.is_err() {
                "开机自启（无法读取）"
            } else {
                "开机自启"
            }));
        }
        body = body.child(
            row.child(
                Switch::new("startup")
                    .checked(matches!(
                        registered,
                        Ok(startup::Registration::Current | startup::Registration::Other(_))
                    ))
                    .on_click(cx.listener(|_, value: &bool, _, cx| {
                        if let Err(e) = startup::set(*value) {
                            native::message(&format!("开机自启设置失败\n{e:#}"))
                        }
                        cx.notify()
                    })),
            ),
        );
        for (i, (label, current, values)) in rows.into_iter().enumerate() {
            let mut group = div()
                .flex()
                .gap(px(2.))
                .p(px(3.))
                .rounded(px(9.))
                .bg(rgba(0x8193a71c));
            for &val in values {
                let selected = current == val;
                let text = match i {
                    0 => {
                        if val == 0 {
                            "浅色".into()
                        } else {
                            "深色".into()
                        }
                    }
                    1 => format!("{val}%"),
                    _ => val.to_string(),
                };
                group = group.child(
                    div()
                        .id(("value", i * 1000 + val))
                        .px(px(9.))
                        .h(px(26.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .rounded(px(6.))
                        .text_size(px(12.))
                        .when(selected, |v| {
                            v.bg(rgb(if dark { 0x425874 } else { 0xffffff }))
                                .shadow_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(!selected, |v| v.hover(|s| s.bg(rgba(0x8094aa25))))
                        .child(text)
                        .on_click(cx.listener(move |s, _, _, cx| s.change(i + 1, val, cx))),
                );
            }
            body = body.child(line(label).child(group))
        }
        let storage = l.storage_dir();
        let title = if cx.global::<State>().migrating {
            "迁移中…"
        } else {
            "更改位置…"
        };
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .h(px(58.))
                .child(
                    div()
                        .id("storage-path")
                        .flex_1()
                        .min_w_0()
                        .cursor_pointer()
                        .child("普通格收纳位置")
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.))
                                .opacity(0.7)
                                .child(storage.display().to_string()),
                        )
                        .on_click(move |_, _, _| shell::open(&storage)),
                )
                .child(
                    Button::new("storage")
                        .label(title)
                        .on_click(|_, _, cx| migration::pick(cx)),
                ),
        );
        body = body.child(
            line("窗口位置与大小").child(
                Button::new("reset")
                    .label("重置布局")
                    .on_click(cx.listener(|s, _, _, cx| s.change(6, 0, cx))),
            ),
        );
        body.child(
            div()
                .flex()
                .gap_2()
                .mt_4()
                .child(
                    Button::new("add")
                        .label("新建收纳格")
                        .on_click(|_, _, cx| add(None, cx)),
                )
                .child(
                    Button::new("map")
                        .primary()
                        .label("映射文件夹")
                        .on_click(|_, _, cx| pick(cx)),
                )
                .child(
                    Button::new("data")
                        .label("配置目录")
                        .on_click(|_, _, _| shell::open(&store::home())),
                ),
        )
    }
    fn row(&self, i: usize) -> Div {
        let item = self.items[i].clone();
        let p = item.path.clone();
        let reveal = p.clone();
        let dir = item.dir;
        div()
            .flex()
            .h(px(56.))
            .w_full()
            .items_center()
            .gap_3()
            .child(glyph(if dir { Glyph::Folder } else { Glyph::File }, 20.))
            .child(
                div()
                    .id(("result", i))
                    .flex_1()
                    .min_w_0()
                    .cursor_pointer()
                    .on_click(move |_, _, _| shell::open(&p))
                    .child(div().truncate().child(item.name))
                    .child(
                        div()
                            .truncate()
                            .opacity(0.65)
                            .text_size(px(11.))
                            .child(item.path.display().to_string()),
                    ),
            )
            .child(
                Button::new(("reveal", i))
                    .label("定位")
                    .on_click(move |_, _, _| shell::reveal(&reveal)),
            )
            .when(dir, |s| {
                s.child(
                    Button::new(("map", i))
                        .label("映射")
                        .on_click(move |_, _, cx| add(Some(item.path.clone()), cx)),
                )
            })
    }
}
impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = cx.global::<State>().layout.dark;
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p(px(21.))
            .font_family("Microsoft YaHei UI")
            .text_size(px(14.))
            .bg(rgb(if dark { 0x1e232c } else { 0xf8f9fb }))
            .text_color(rgb(if dark { 0xf0f3f7 } else { 0x263343 }));
        if let Some(field) = &self.input {
            root = root.child(Input::new(field));
        }
        match self.mode {
            Mode::Settings => root.child(self.settings(cx).with_animation(
                "appear",
                Animation::new(Duration::from_millis(115)).with_max_fps(60.),
                |v, t| v.opacity(0.7 + t * 0.3),
            )),
            Mode::Search => {
                if search::server().is_none() {
                    let exe = search::installed();
                    return root
                        .child("Everything 尚未运行，桌面格子仍可正常使用。")
                        .child(
                            Button::new("install")
                                .label(if exe.is_some() {
                                    "启动 Everything"
                                } else {
                                    "前往官网下载"
                                })
                                .on_click(move |_, _, _| {
                                    shell::open(exe.as_deref().unwrap_or_else(|| {
                                        std::path::Path::new("https://www.voidtools.com/downloads/")
                                    }))
                                }),
                        )
                        .child(
                            Button::new("retry")
                                .label("重新连接")
                                .on_click(cx.listener(|s, _, _, cx| s.find(cx))),
                        );
                }
                root.child(
                    div()
                        .opacity(0.72)
                        .text_size(px(12.))
                        .child(self.status.clone()),
                )
                .child(
                    uniform_list(
                        "results",
                        self.items.len(),
                        cx.processor(|s, range: std::ops::Range<usize>, _, _| {
                            range.map(|i| s.row(i)).collect()
                        }),
                    )
                    .flex_1()
                    .min_h_0()
                    .w_full(),
                )
            }
            _ => root.child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel")
                            .label("取消")
                            .on_click(|_, w, _| w.remove_window()),
                    )
                    .child(
                        Button::new("ok")
                            .primary()
                            .label("确定")
                            .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
                    ),
            ),
        }
    }
}
