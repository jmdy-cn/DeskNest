use super::*;
use crate::icons::{self, Key};
use crate::store::{Item, Watch};
use gpui_kit::{assets::IconName as Glyph, prelude::*};
use std::{
    collections::{HashSet, VecDeque},
    ops::Range,
    sync::Arc,
};

pub fn glyph(g: Glyph, n: f32) -> component::Icon {
    component::Icon::new(g).size(px(n)).flex_shrink_0()
}
fn tool(hover: bool, id: &'static str, g: Glyph) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(29.))
        .rounded(px(7.))
        .cursor_pointer()
        .when(hover, |button| {
            button
                .hover(|s| s.bg(rgba(0x8497ae38)))
                .tooltip(move |w, cx| {
                    component::tooltip::Tooltip::new(match id {
                        "fold" => "折叠或展开",
                        "new" => "新建或映射",
                        "search" => "全局搜索",
                        "up" => "上一级",
                        _ => "更多操作",
                    })
                    .build(w, cx)
                })
        })
        .child(glyph(g, 16.))
}
struct Ghost(String);
impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(rgb(0x325477))
            .text_color(white())
            .child(self.0.clone())
    }
}
pub struct Fence {
    pub id: u64,
    h: usize,
    window: AnyWindowHandle,
    dir: PathBuf,
    items: Vec<Item>,
    selected: Option<PathBuf>,
    filter: String,
    watch: Option<Watch>,
    listener: Option<Task<()>>,
    scan: Option<Task<()>>,
    error: Option<String>,
    pub(super) scroll: UniformListScrollHandle,
    pub(super) icon_pixels: u32,
    images: HashMap<Key, Option<Arc<RenderImage>>>,
    recent: VecDeque<Key>,
    pending: HashSet<Key>,
    epoch: u64,
    #[cfg(test)]
    pub hover_rendered: Option<bool>,
}
impl Fence {
    pub fn new(b: BoxSpec, h: usize, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut s = Self {
            id: b.id,
            h,
            window: w.window_handle(),
            dir: cx.global::<State>().layout.root(&b),
            items: vec![],
            selected: None,
            filter: String::new(),
            watch: None,
            listener: None,
            scan: None,
            error: None,
            scroll: UniformListScrollHandle::new(),
            icon_pixels: 0,
            images: Default::default(),
            recent: Default::default(),
            pending: Default::default(),
            epoch: 0,
            #[cfg(test)]
            hover_rendered: None,
        };
        cx.on_release(|s, cx| {
            cx.global_mut::<State>().fences.remove(&s.h);
            s.clear(cx)
        })
        .detach();
        cx.observe_window_bounds(w, |s, w, cx| {
            let r = native::rect(s.h);
            let sz = w.viewport_size();
            if r.left <= -30000 || sz.width < px(240.) {
                return;
            }
            let Some(b) = cx
                .global_mut::<State>()
                .layout
                .boxes
                .iter_mut()
                .find(|b| b.id == s.id)
            else {
                return;
            };
            let scale = w.scale_factor();
            let width = (r.right - r.left) as f32 / scale;
            let height = if !b.folded && sz.height >= px(112.) {
                (r.bottom - r.top) as f32 / scale
            } else {
                b.height
            };
            if (b.x, b.y, b.width, b.height) == (r.left, r.top, width, height) {
                return;
            }
            b.x = r.left;
            b.y = r.top;
            b.width = width;
            b.height = height;
            save(cx);
            cx.notify();
        })
        .detach();
        s.listen(cx);
        s
    }
    pub fn spec<'a>(&self, cx: &'a App) -> &'a BoxSpec {
        cx.global::<State>()
            .layout
            .boxes
            .iter()
            .find(|b| b.id == self.id)
            .unwrap()
    }
    pub fn edit(&self, cx: &mut App, change: impl FnOnce(&mut BoxSpec)) {
        if let Some(b) = cx
            .global_mut::<State>()
            .layout
            .boxes
            .iter_mut()
            .find(|b| b.id == self.id)
        {
            change(b);
            save(cx)
        }
    }
    pub fn clear(&mut self, cx: &mut App) {
        self.clear_images(cx, None)
    }
    fn clear_images(&mut self, cx: &mut App, mut current: Option<&mut Window>) {
        self.epoch += 1;
        self.pending.clear();
        self.recent.clear();
        for im in self.images.drain().filter_map(|(_, v)| v) {
            cx.drop_image(im, current.as_deref_mut());
        }
    }
    pub fn relocate_root(&mut self, cx: &mut Context<Self>) {
        let spec = self.spec(cx);
        if spec.mapping.is_none() {
            self.dir = cx.global::<State>().layout.root(spec);
            self.filter.clear();
            self.listen(cx);
        }
    }
    fn listen(&mut self, cx: &mut Context<Self>) {
        self.scroll = UniformListScrollHandle::new();
        self.watch = None;
        self.listener = None;
        self.scan = None;
        self.items = Vec::new();
        self.selected = None;
        self.error = None;
        self.clear(cx);
        cx.notify();
        if self.spec(cx).folded {
            return;
        }
        if let Ok((watch, rx)) = Watch::start(self.dir.clone()) {
            self.watch = Some(watch);
            self.listener = Some(cx.spawn(async move |weak, cx| {
                // Watch::start signals readiness before the first scan, so a
                // change during enumeration cannot fall into a startup gap.
                if rx.recv().await.is_ok() && weak.update(cx, |s, cx| s.reload(cx)).is_err() {
                    return;
                }
                while rx.recv().await.is_ok() {
                    cx.background_executor()
                        .timer(Duration::from_millis(120))
                        .await;
                    while rx.try_recv().is_ok() {}
                    if weak.update(cx, |s, cx| s.reload(cx)).is_err() {
                        break;
                    }
                }
                let _ = weak.update(cx, |s, cx| {
                    s.watch = None;
                    s.reload(cx);
                    cx.notify()
                });
            }));
        } else {
            self.reload(cx);
        }
    }
    fn reload(&mut self, cx: &mut Context<Self>) {
        let dir = self.dir.clone();
        let order: Vec<_> = self
            .spec(cx)
            .order
            .iter()
            .filter(|p| p.parent() == Some(dir.as_path()))
            .cloned()
            .collect();
        let q = self.filter.to_lowercase();
        let scan = cx.background_executor().spawn(async move {
            let mut list = store::entries(&dir, &order)?;
            if !q.is_empty() {
                list.retain(|e| e.name.to_lowercase().contains(&q))
            }
            anyhow::Ok(list)
        });
        self.scan = Some(cx.spawn(async move |weak, cx| {
            let result = scan.await;
            let _ = weak.update(cx, |s, cx| {
                match result {
                    Ok(v) => {
                        s.error = (s.watch.is_none()).then(|| "监听已停止，请在菜单中刷新".into());
                        if let Some(path) = &s.selected
                            && !v.iter().any(|item| item.path == *path)
                        {
                            s.selected = None;
                        }
                        s.items = v
                    }
                    Err(e) => {
                        s.items.clear();
                        s.error = Some(format!("无法读取 · {e}"))
                    }
                }
                cx.notify();
            });
        }));
    }
    pub fn filter(&mut self, q: String, cx: &mut Context<Self>) {
        self.scroll = UniformListScrollHandle::new();
        self.filter = q;
        if self.spec(cx).folded {
            self.fold(cx)
        } else {
            self.reload(cx)
        }
        cx.notify()
    }
    fn fold(&mut self, cx: &mut Context<Self>) {
        self.edit(cx, |b| b.folded = !b.folded);
        self.sync_frame(cx);
        self.listen(cx);
    }
    pub fn sync_frame(&self, cx: &mut App) {
        let window = self.window;
        let b = self.spec(cx).clone();
        let h = self.h;
        // A synchronous WM_SIZE can arrive while the view is borrowed.
        // Reconcile GPUI's viewport once the native resize is complete.
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, w, cx| {
                native::place(h, &b);
                w.bounds_changed(cx);
            });
        });
    }
    pub fn receive(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        if cx.global::<State>().moving {
            native::message("正在移动文件，请稍后再试。");
            return;
        }
        let to = self.dir.clone();
        let from = paths
            .iter()
            .take(5)
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let kind = if self.spec(cx).mapping.is_some() {
            "映射的真实目录"
        } else {
            "收纳目录"
        };
        let view = cx.weak_entity();
        confirm::ask(
            "移动文件",
            format!(
                "确定将 {} 项移动到{kind}？\n{}\n\n来源{}\n{}\n\n原位置将不再保留这些项目。同名项目跳过。",
                paths.len(),
                to.display(),
                if paths.len() > 5 {
                    "（仅列出前 5 项）"
                } else {
                    ""
                },
                from
            ),
            cx,
            move |cx| {
                let _ = view.update(cx, |s, cx| {
                    if s.dir == to && !cx.global::<State>().moving {
                        s.move_files(paths, to, cx)
                    } else {
                        native::message("目标目录已变化或有移动操作正在进行，请重新拖入。");
                    }
                });
            },
        );
    }
    fn move_files(&self, paths: Vec<PathBuf>, to: PathBuf, cx: &mut Context<Self>) {
        cx.global_mut::<State>().moving = true;
        cx.refresh_windows();
        let work = cx.background_executor().spawn(async move {
            let mut failures = vec![];
            for p in paths {
                if let Err(e) = store::relocate(&p, &to) {
                    failures.push(format!("{} · {e:#}", store::label(&p)))
                }
            }
            failures
        });
        cx.spawn(async move |_, cx| {
            let failures = work.await;
            cx.update(|cx| {
                cx.global_mut::<State>().moving = false;
                cx.refresh_windows();
            });
            if !failures.is_empty() {
                native::message(&format!(
                    "{} 项需要检查\n{}",
                    failures.len(),
                    failures.into_iter().take(5).collect::<Vec<_>>().join("\n")
                ))
            }
        })
        .detach()
    }
    pub(super) fn menu(&mut self, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        menu::show(menu::FENCE, cx, move |command, cx| {
            let _ = view.update(cx, |s, cx| s.command(command, cx));
        });
    }
    fn command(&mut self, command: menu::Command, cx: &mut Context<Self>) {
        use menu::Command::*;
        match command {
            Browse => shell::open(&self.dir),
            Rename => panel::show(
                Mode::Rename(cx.weak_entity(), self.spec(cx).name.clone()),
                cx,
            ),
            Filter => panel::show(Mode::Filter(cx.weak_entity(), self.filter.clone()), cx),
            Refresh => self.listen(cx),
            Remove => {
                let b = self.spec(cx);
                let id = self.id;
                let owner = self.window;
                let detail = format!(
                    "从桌面移除“{}”？\n\n文件和目录会保留在原处\n{}",
                    b.name,
                    cx.global::<State>().layout.root(b).display()
                );
                confirm::ask("移除格子", detail, cx, move |cx| {
                    let mut next = cx.global::<State>().layout.clone();
                    let Some(index) = next.boxes.iter().position(|b| b.id == id) else {
                        return;
                    };
                    if cx.global::<State>().moving {
                        native::message("正在移动文件，请稍后再移除格子。");
                        return;
                    }
                    next.boxes.remove(index);
                    // Keep the spec visible to GPUI until its window is closed.
                    let result = owner
                        .update(cx, |_, w, _| {
                            next.save()?;
                            w.remove_window();
                            anyhow::Ok(())
                        })
                        .and_then(|r| r);
                    if let Err(e) = result {
                        native::message(&format!("未能移除格子\n{e:#}"));
                        return;
                    }
                    let empty = next.boxes.is_empty();
                    cx.global_mut::<State>().layout = next;
                    if empty {
                        panel::show(Mode::Settings, cx);
                    }
                });
            }
            _ => command.run(cx),
        }
    }
    fn enter(&mut self, e: &Item, cx: &mut Context<Self>) {
        if e.dir {
            self.dir = e.path.clone();
            self.filter.clear();
            self.listen(cx)
        } else {
            shell::open(&e.path)
        }
    }
    fn image(&mut self, index: usize, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        let item = &self.items[index];
        let key = Key::for_item(item);
        if let Some(im) = self.images.get(&key) {
            if let Some(at) = self.recent.iter().position(|k| k == &key) {
                self.recent.remove(at);
                self.recent.push_back(key);
            }
            return im.clone();
        }
        if self.pending.len() >= 6 || !self.pending.insert(key.clone()) {
            return None;
        }
        let path = item.path.clone();
        let size = self.icon_pixels;
        let epoch = self.epoch;
        let task = cx
            .background_executor()
            .spawn(async move { (key, icons::load(&path, size).map(Arc::new)) });
        cx.spawn(async move |s, cx| {
            let (p, im) = task.await;
            let _ = s.update(cx, |s, cx| {
                if s.epoch != epoch {
                    return;
                }
                s.pending.remove(&p);
                let cap = cx.global::<State>().layout.cache;
                if s.images.len() >= cap
                    && let Some(old) = s.recent.pop_front()
                    && let Some(Some(im)) = s.images.remove(&old)
                {
                    cx.drop_image(im, None)
                }
                s.recent.push_back(p.clone());
                s.images.insert(p, im);
                cx.notify()
            });
        })
        .detach();
        None
    }
    fn rows(
        &mut self,
        range: Range<usize>,
        cols: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let l = &cx.global::<State>().layout;
        let icon = l.icon as f32;
        let gap = l.gap as f32;
        let width = (f32::from(w.viewport_size().width) - 24.) / cols as f32;
        // uniform_list measures row zero even when scrolled away. Reserve its slots
        // so the two ranges cannot keep evicting each other on every frame.
        let limit = if range.start == 0 {
            l.cache
        } else {
            l.cache.saturating_sub(cols)
        };
        let first = range.start * cols;
        let end = (range.end * cols).min(self.items.len());
        // Only warm adjacent rows after the visible icons have had first pick.
        // GPUI also measures row 0 in isolation, even far down the list.
        let ahead = if range == (0..1) { 0 } else { cols * 2 };
        let until = (end + ahead).min(first + limit).min(self.items.len());
        let hover = native::owns_pointer(self.h);
        #[cfg(test)]
        {
            self.hover_rendered = Some(hover);
        }
        let lines = range
            .map(|row| {
                let mut line = div().flex().h(px(icon + 38. + gap)).w_full().px(px(4.));
                for i in row * cols..((row + 1) * cols).min(self.items.len()) {
                    let e = self.items[i].clone();
                    let p = e.path.clone();
                    let open = e.clone();
                    let context = e.clone();
                    let image = if i - first < limit {
                        self.image(i, cx)
                    } else {
                        None
                    };
                    let pic = match image {
                        Some(im) => img(im).size(px(icon)).into_any_element(),
                        None => glyph(if e.dir { Glyph::Folder } else { Glyph::File }, icon)
                            .into_any_element(),
                    };
                    let full_name = e.name.clone();
                    let cell = div()
                        .id(("file", i))
                        .when(hover, |cell| {
                            cell.tooltip(move |w, cx| {
                                component::tooltip::Tooltip::new(full_name.clone()).build(w, cx)
                            })
                        })
                        .w(px(width))
                        .h(px(icon + 38. + gap - 3.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(5.))
                        .rounded(px(9.))
                        .when(self.selected.as_ref() == Some(&p), |s| {
                            s.bg(rgba(0x649be744))
                        })
                        .when(hover, |cell| cell.hover(|s| s.bg(rgba(0x8da7be30))))
                        .child(pic)
                        .child(
                            div()
                                .max_w(px(width - 12.))
                                .truncate()
                                .text_size(px(12.))
                                .child(e.name.clone()),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, ev: &MouseDownEvent, _, cx| {
                                s.selected = Some(open.path.clone());
                                if ev.click_count == 2 {
                                    s.enter(&open, cx)
                                }
                                cx.notify()
                            }),
                        )
                        .on_mouse_up(
                            MouseButton::Right,
                            cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                s.selected = Some(context.path.clone());
                                cx.notify();
                                let item = context.clone();
                                let view = cx.weak_entity();
                                menu::show(menu::FILE, cx, move |cmd, cx| {
                                    use menu::Command::*;
                                    match cmd {
                                        Open => {
                                            let _ = view.update(cx, |s, cx| s.enter(&item, cx));
                                        }
                                        Reveal => shell::reveal(&item.path),
                                        CopyPath => {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                item.path.display().to_string(),
                                            ))
                                        }
                                        MapFolder => {
                                            if let Some(dir) = if item.dir {
                                                Some(item.path)
                                            } else {
                                                item.path.parent().map(PathBuf::from)
                                            } {
                                                add(Some(dir), cx)
                                            }
                                        }
                                        _ => {}
                                    }
                                });
                            }),
                        )
                        .drag_over::<PathBuf>(|s, _, _, _| s.bg(rgba(0x629cdf50)))
                        .on_drag(p, |p, _, _, cx| cx.new(|_| Ghost(store::label(p))))
                        .on_drop(cx.listener(move |s, path: &PathBuf, _, cx| {
                            if let Some(j) = s.items.iter().position(|x| &x.path == path)
                                && i < s.items.len()
                                && s.filter.is_empty()
                            {
                                let e = s.items.remove(j);
                                s.items.insert(i, e);
                                s.edit(cx, |b| {
                                    b.order.retain(|p| p.parent() != Some(s.dir.as_path()));
                                    b.order.extend(s.items.iter().map(|e| e.path.clone()))
                                });
                                cx.notify()
                            }
                        }));
                    line = line.child(cell);
                }
                line
            })
            .collect();
        for index in end..until {
            if self.pending.len() >= 6 {
                break;
            }
            self.image(index, cx);
        }
        lines
    }
}
impl Render for Fence {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pixels = icons::physical_size(cx.global::<State>().layout.icon, w.scale_factor());
        if pixels != self.icon_pixels {
            self.clear_images(cx, Some(w));
            self.icon_pixels = pixels;
        }
        let l = &cx.global::<State>().layout;
        let b = self.spec(cx);
        let folded = b.folded;
        let mapped = b.mapping.is_some();
        let sub = self.dir != l.root(b);
        let fg = if l.dark { 0xf4f6fa } else { 0x192735 };
        let muted = if l.dark { 0xb9c4d2 } else { 0x485c72 };
        let bg = if l.dark { 0x1c232d00 } else { 0xf5f8fb00 };

        let cols = ((f32::from(w.viewport_size().width) - 24.)
            / (l.icon as f32 + 32. + l.gap as f32))
            .max(1.) as usize;
        let hover = native::owns_pointer(self.h);
        let header = div()
            .w_full()
            .flex()
            .items_center()
            .px(px(10.))
            .h(px(if folded { 54. } else { 44. }))
            .flex_shrink_0()
            .gap(px(3.))
            .child(
                tool(
                    hover,
                    "fold",
                    if folded {
                        Glyph::ChevronRight
                    } else {
                        Glyph::ChevronDown
                    },
                )
                .on_click(cx.listener(|s, _, _, cx| s.fold(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(b.name.clone()),
                    )
                    .when(!folded && !self.items.is_empty(), |s| {
                        s.child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(muted))
                                .child(self.items.len().to_string()),
                        )
                    }),
            )
            .child(
                tool(hover, "new", Glyph::Plus)
                    .on_click(|_, _, cx| menu::show(menu::ADD, cx, menu::Command::run)),
            )
            .child(
                tool(hover, "search", Glyph::Search)
                    .on_click(|_, _, cx| panel::show(Mode::Search, cx)),
            )
            .child(
                tool(hover, "more", Glyph::Ellipsis)
                    .on_click(cx.listener(|s, _, _, cx| s.menu(cx))),
            );
        let mut root = div()
            .id("fence")
            .size_full()
            .overflow_hidden()
            .child(surface::surface(
                rgba(bg | (l.opacity as u32 * 255 / 100)),
                26.,
            ))
            .on_mouse_up(MouseButton::Right, cx.listener(|s, _, _, cx| s.menu(cx)))
            .text_color(rgb(fg))
            .text_size(px(14.))
            .font_family("Microsoft YaHei UI")
            .flex()
            .flex_col()
            .child(header)
            .drag_over::<ExternalPaths>(|s, _, _, _| {
                s.rounded(px(18.)).border_2().border_color(rgb(0x7bc4ed))
            })
            .on_drop(cx.listener(|s, p: &ExternalPaths, _, cx| s.receive(p.0.to_vec(), cx)))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if cx.has_active_drag()
                        && let Some(p) = s.selected.clone()
                    {
                        let dest = native::under_cursor();
                        if dest != s.h {
                            native::send(Event::Drop(dest, p))
                        }
                    }
                }),
            );
        if !folded {
            let hint = if cx.global::<State>().migrating {
                "正在迁移收纳位置…".into()
            } else if cx.global::<State>().moving {
                "正在移动文件…".into()
            } else if self.watch.is_none() && !self.items.is_empty() {
                "监听已停止，请在菜单中刷新".into()
            } else if !self.filter.is_empty() {
                format!("筛选 · {}   ×", self.filter)
            } else if sub {
                store::label(&self.dir)
            } else if mapped {
                format!("映射  ·  {}", self.dir.display())
            } else {
                "本地收纳".into()
            };
            root = root.child(
                div()
                    .flex()
                    .items_center()
                    .px(px(15.))
                    .h(px(29.))
                    .flex_shrink_0()
                    .gap(px(7.))
                    .text_color(rgb(muted))
                    .text_size(px(11.))
                    .when(sub, |s| {
                        s.child(tool(hover, "up", Glyph::ArrowUp).on_click(cx.listener(
                            |s, _, _, cx| {
                                s.dir.pop();
                                s.filter.clear();
                                s.listen(cx)
                            },
                        )))
                    })
                    .child(glyph(
                        if mapped {
                            Glyph::FolderOpen
                        } else {
                            Glyph::Inbox
                        },
                        14.,
                    ))
                    .child(
                        div()
                            .id("path")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .cursor_pointer()
                            .child(hint)
                            .on_click(cx.listener(|s, _, _, cx| {
                                if s.filter.is_empty() {
                                    shell::open(&s.dir)
                                } else {
                                    s.filter(String::new(), cx)
                                }
                            })),
                    )
                    .child(
                        div()
                            .id("filter")
                            .cursor_pointer()
                            .when(hover, |filter| {
                                filter.hover(|s| s.text_color(rgb(0x70adde)))
                            })
                            .child("筛选")
                            .on_click(cx.listener(|s, _, _, cx| {
                                panel::show(Mode::Filter(cx.weak_entity(), s.filter.clone()), cx)
                            })),
                    ),
            );
            if self.items.is_empty() {
                let label = self.error.clone().unwrap_or_else(|| {
                    if !self.filter.is_empty() {
                        "没有匹配项"
                    } else if mapped {
                        "文件夹为空"
                    } else {
                        "拖入文件或文件夹，确认后移动"
                    }
                    .to_string()
                });
                root = root.child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .items_center()
                        .justify_center()
                        .text_color(rgb(muted))
                        .text_size(px(13.))
                        .child(if self.error.is_some() {
                            glyph(Glyph::CircleAlert, 32.).into_any_element()
                        } else if mapped {
                            glyph(Glyph::FolderOpen, 36.).into_any_element()
                        } else {
                            surface::mark(52., cx).into_any_element()
                        })
                        .child(label)
                        .child(
                            div()
                                .id("map")
                                .cursor_pointer()
                                .text_color(rgb(if l.dark { 0x9acaff } else { 0x2468ac }))
                                .child(if self.error.is_some() {
                                    "重新加载"
                                } else if !self.filter.is_empty() {
                                    "清除筛选"
                                } else if mapped {
                                    "在资源管理器中打开"
                                } else {
                                    "映射文件夹"
                                })
                                .on_click(cx.listener(|s, _, _, cx| {
                                    if s.error.is_some() {
                                        s.listen(cx)
                                    } else if !s.filter.is_empty() {
                                        s.filter(String::new(), cx)
                                    } else if s.spec(cx).mapping.is_some() {
                                        shell::open(&s.dir)
                                    } else {
                                        pick(cx)
                                    }
                                })),
                        ),
                );
            } else {
                let rows = self.items.len().div_ceil(cols);
                use component::scroll::{Scrollbar, ScrollbarMode};
                let tint = if l.dark { 0xdde9f900 } else { 0x243e5900 };
                let bar = Scrollbar::vertical(&self.scroll)
                    .mode(ScrollbarMode::Always)
                    .styles(|s| {
                        s.track(|t| {
                            t.width(px(10.))
                                .bg(transparent_black())
                                .border_color(transparent_black())
                        })
                        .track_hover(|t| {
                            t.bg(transparent_black()).border_color(transparent_black())
                        })
                        .track_active(|t| {
                            t.bg(transparent_black()).border_color(transparent_black())
                        })
                        .thumb(|t| {
                            t.width(px(3.))
                                .radius(px(1.5))
                                .inset(px(2.))
                                .min_length(px(26.))
                                .bg(rgba(tint | 0x52))
                        })
                        .thumb_hover(|t| {
                            t.width(px(5.))
                                .radius(px(2.5))
                                .inset(px(2.))
                                .min_length(px(26.))
                                .bg(rgba(tint | 0x85))
                        })
                        .thumb_active(|t| {
                            t.width(px(5.))
                                .radius(px(2.5))
                                .inset(px(2.))
                                .min_length(px(26.))
                                .bg(rgba(tint | 0xad))
                        })
                    });
                // Leave the native 6 DIP resize strip outside the track.
                root = root.child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .mx(px(6.))
                        .mb(px(8.))
                        .child(
                            uniform_list(
                                "items",
                                rows,
                                cx.processor(move |s, range, w, cx| s.rows(range, cols, w, cx)),
                            )
                            .track_scroll(&self.scroll)
                            .flex_1()
                            .min_h_0()
                            .w_full(),
                        )
                        .child(bar),
                );
            }
        }
        root
    }
}

#[cfg(test)]
impl Fence {
    pub fn snapshot(&self) -> (PathBuf, usize, bool, usize) {
        (
            self.dir.clone(),
            self.items.len(),
            self.watch.is_some(),
            self.images.len(),
        )
    }
    pub fn toggle_fold(&mut self, cx: &mut Context<Self>) {
        self.fold(cx)
    }
}
