use super::*;
use gpui_kit::{component::button::*, prelude::*};

type Action = Box<dyn FnOnce(&mut App)>;

pub struct Confirm {
    focus: FocusHandle,
    handle: AnyWindowHandle,
    label: &'static str,
    detail: String,
    action: Option<Action>,
}

// Never run a nested Win32 dialog loop while GPUI holds a window or view.
pub fn ask(
    label: &'static str,
    detail: String,
    cx: &mut App,
    action: impl FnOnce(&mut App) + 'static,
) {
    if let Some(active) = &cx.global::<State>().confirm
        && let Ok(handle) = active.read_with(cx, |v, _| v.handle)
        && handle.update(cx, |_, w, _| w.activate_window()).is_ok()
    {
        return;
    }
    show(label, detail, Some(Box::new(action)), cx);
}
pub fn notice(detail: String, cx: &mut App) {
    show("确定", detail, None, cx);
}
fn show(label: &'static str, detail: String, action: Option<Action>, cx: &mut App) {
    let height = (detail.lines().count() as f32 * 24. + 145.).clamp(220., 420.);
    let opts = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(format!("DeskNest  ·  {label}").into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(510.), px(height)),
            cx,
        ))),
        is_minimizable: false,
        ..Default::default()
    };
    gpui_kit::open_window(opts, cx, move |w, cx| {
        let view = cx.new(|cx| {
            panel::style_titlebar(w, cx);
            let focus = cx.focus_handle();
            w.focus(&focus, cx);
            Confirm {
                focus,
                handle: w.window_handle(),
                label,
                // Allow wrapping at directory boundaries in the display text only.
                detail: detail.replace('\\', "\\\u{200b}"),
                action,
            }
        });
        if view.read(cx).action.is_some() {
            cx.global_mut::<State>().confirm = Some(view.downgrade());
        }
        view
    })
    .detach_and_log_err(cx);
}

impl Confirm {
    fn accept(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        w.remove_window();
        if let Some(action) = self.action.take() {
            cx.defer(action);
        }
    }
}

impl Render for Confirm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = cx.global::<State>().layout.dark;
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(|e, w, _| {
                if e.keystroke.key == "escape" {
                    w.remove_window()
                }
            })
            .flex()
            .flex_col()
            .p(px(22.))
            .gap_4()
            .font_family("Microsoft YaHei UI")
            .text_size(px(14.))
            .line_height(px(23.))
            .bg(rgb(if dark { 0x1e232c } else { 0xf8f9fb }))
            .text_color(rgb(if dark { 0xf0f3f7 } else { 0x263343 }))
            .child(
                div()
                    .id("detail")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.detail.clone()),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .when(self.action.is_some(), |row| {
                        row.child(
                            Button::new("cancel")
                                .label("取消")
                                .on_click(|_, w, _| w.remove_window()),
                        )
                    })
                    .child(
                        Button::new("accept")
                            .primary()
                            .label(self.label)
                            .on_click(cx.listener(|s, _, w, cx| s.accept(w, cx))),
                    ),
            )
    }
}
#[cfg(test)]
pub fn respond(cx: &mut App, expected: &str, yes: bool) {
    let view = cx.global::<State>().confirm.clone().unwrap();
    let handle = view.read_with(cx, |s, _| s.handle).unwrap();
    handle
        .update(cx, |_, w, cx| {
            view.update(cx, |s, cx| {
                assert_eq!(s.label, expected);
                if yes {
                    s.accept(w, cx)
                } else {
                    w.remove_window()
                }
            })
            .unwrap()
        })
        .unwrap()
}
