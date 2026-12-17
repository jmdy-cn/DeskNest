mod desktop_layer;
use crate::{search, store::Item};
use gpui_kit::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{path::PathBuf, sync::OnceLock};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::DataExchange::COPYDATASTRUCT,
        UI::{Accessibility::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, w},
};

pub enum Event {
    Notice(String),
    Tray,
    Settings,
    Search,
    Dismiss,
    HoverChanged(usize),
    Results(u32, Vec<Item>),
    Anchor,
    Display,
    Drop(usize, PathBuf),
}
static EVENTS: OnceLock<async_channel::Sender<Event>> = OnceLock::new();
static CREATED: OnceLock<u32> = OnceLock::new();
pub fn send(e: Event) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.try_send(e);
    }
}
pub fn hwnd(w: &Window) -> usize {
    let RawWindowHandle::Win32(h) = HasWindowHandle::window_handle(w).unwrap().as_raw() else {
        unreachable!()
    };
    h.hwnd.get() as usize
}
fn handle(n: usize) -> HWND {
    HWND(n as _)
}
pub fn message(s: &str) {
    send(Event::Notice(s.to_owned()));
}
pub fn startup_error(s: &str) {
    unsafe {
        let _ = MessageBoxW(
            None,
            &HSTRING::from(s),
            w!("DeskNest"),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}
pub fn menu_origin() -> POINT {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        p
    }
}
pub fn style_caption(w: &Window, dark: bool) {
    let h = handle(hwnd(w));
    // Windows 11 accepts explicit COLORREF (BGR). Earlier builds can still
    // honor the dark-mode preference without a custom caption color.
    let colors = if dark {
        (0x2c231e, 0xf7f3f0)
    } else {
        (0xfbf9f8, 0x433326)
    };
    for (key, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark)),
        (DWMWA_CAPTION_COLOR, colors.0),
        (DWMWA_TEXT_COLOR, colors.1),
    ] {
        unsafe {
            let _ = DwmSetWindowAttribute(h, key, (&value as *const u32).cast(), 4);
        }
    }
}
fn frameless(h: HWND) {
    unsafe {
        let policy = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_NCRENDERING_POLICY,
            (&policy as *const DWMNCRENDERINGPOLICY).cast(),
            4,
        );
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_BORDER_COLOR,
            (&0xfffffffeu32 as *const u32).cast(),
            4,
        );
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&DWMWCP_DONOTROUND as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            4,
        );
    }
}
fn menu_axis(cursor: i32, size: i32, start: i32, end: i32) -> i32 {
    let preferred = if end - cursor < size && cursor - start > end - cursor {
        cursor - size
    } else {
        cursor
    };
    preferred.clamp(start, (end - size).max(start))
}
pub fn show_menu(n: usize, p: POINT, width: f32, height: f32) {
    unsafe {
        let h = handle(n);
        frameless(h);
        SetWindowLongW(h, GWL_STYLE, WS_POPUP.0 as i32);
        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let work = info.rcWork;
        // Move the hidden HWND first so GetDpiForWindow samples the target screen.
        let _ = SetWindowPos(
            h,
            None,
            p.x,
            p.y,
            1,
            1,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        let d = GetDpiForWindow(h) as f32 / 96.;
        let width = (width * d).ceil() as i32;
        let height = (height * d).ceil() as i32;
        let x = menu_axis(p.x, width, work.left, work.right);
        let y = menu_axis(p.y, height, work.top, work.bottom);
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), x, y, width, height, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(h);
    }
}
pub fn under_cursor() -> usize {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        WindowFromPoint(p).0 as usize
    }
}
pub fn rect(n: usize) -> RECT {
    unsafe {
        let mut r = RECT::default();
        let _ = GetWindowRect(handle(n), &mut r);
        r
    }
}
pub fn place(n: usize, b: &crate::store::BoxSpec) {
    unsafe {
        let h = handle(n);
        let dpi = GetDpiForWindow(h) as f32 / 96.;
        let (mut x, mut y) = (b.x, b.y);
        if MonitorFromPoint(
            POINT {
                x: x.saturating_add(60),
                y: y.saturating_add(20),
            },
            MONITOR_DEFAULTTONULL,
        )
        .is_invalid()
        {
            x = 90;
            y = 90
        }
        let _ = SetWindowPos(
            h,
            None,
            x,
            y,
            (b.width.max(280.) * dpi).round() as i32,
            ((if b.folded { 54. } else { b.height.max(158.) }) * dpi).round() as i32,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        );
        desktop_layer::anchor(&[n]);
    }
}
fn desktop() -> Option<HWND> {
    unsafe {
        let mut last = None;
        while let Ok(h) = FindWindowExW(None, last, w!("WorkerW"), None) {
            if FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).is_ok() {
                return Some(h);
            }
            last = Some(h);
        }
        FindWindowW(w!("Progman"), None).ok()
    }
}
pub fn decorate(n: usize) {
    unsafe {
        let h = handle(n);

        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        SetWindowLongW(
            h,
            GWL_EXSTYLE,
            ((ex & !WS_EX_APPWINDOW.0) | WS_EX_TOOLWINDOW.0) as i32,
        );
        SetWindowLongW(
            h,
            GWL_STYLE,
            ((GetWindowLongW(h, GWL_STYLE) as u32
                & !(WS_CAPTION.0 | WS_MAXIMIZEBOX.0 | WS_MINIMIZEBOX.0))
                | WS_POPUP.0) as i32,
        );
        frameless(h);
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&1u32 as *const u32).cast(),
            4,
        );
        let _ = SetWindowSubclass(h, Some(fence_proc), 1, 0);
    }
}
// GPUI keeps the last client coordinates when Windows reports a leave.
// Track ownership separately, including a direct transition before the old
// window receives WM_MOUSELEAVE. Do not re-enter GPUI from a window proc.
thread_local! {
    static POINTER_OWNER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn owns_pointer(h: usize) -> bool {
    POINTER_OWNER.get() == h
}

pub(super) fn pointer_event(h: usize, inside: bool) {
    let old = POINTER_OWNER.get();
    if !inside && old != h {
        return;
    }
    let current = if inside { h } else { 0 };
    if current == old {
        return;
    }
    POINTER_OWNER.set(current);
    for changed in [old, current] {
        if changed != 0 {
            send(Event::HoverChanged(changed));
        }
    }
}

unsafe extern "system" fn fence_proc(
    h: HWND,
    msg: u32,
    a: WPARAM,
    b: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEMOVE => pointer_event(h.0 as usize, true),
            windows::Win32::UI::Controls::WM_MOUSELEAVE | WM_NCMOUSEMOVE | WM_NCDESTROY => {
                pointer_event(h.0 as usize, false)
            }
            // Keep the sizing loop, but give DWM no non-client strip to paint.
            WM_NCCALCSIZE | WM_NCPAINT => return LRESULT(0),
            WM_NCACTIVATE => return LRESULT(1),
            WM_NCHITTEST => {
                let r = rect(h.0 as usize);
                let x = b.0 as i16 as i32;
                let y = (b.0 >> 16) as i16 as i32;
                let pad = (GetDpiForWindow(h) * 6 / 96) as i32;
                let hit = match (
                    x < r.left + pad,
                    x >= r.right - pad,
                    y < r.top + pad,
                    y >= r.bottom - pad,
                ) {
                    (true, _, true, _) => HTTOPLEFT,
                    (_, true, true, _) => HTTOPRIGHT,
                    (true, _, _, true) => HTBOTTOMLEFT,
                    (_, true, _, true) => HTBOTTOMRIGHT,
                    (true, _, _, _) => HTLEFT,
                    (_, true, _, _) => HTRIGHT,
                    (_, _, true, _) => HTTOP,
                    (_, _, _, true) => HTBOTTOM,
                    _ => return DefSubclassProc(h, msg, a, b),
                };
                return LRESULT(hit as _);
            }
            WM_MOUSEACTIVATE => {
                send(Event::Dismiss);
                return LRESULT(MA_NOACTIVATE as _);
            }
            WM_SIZING if b.0 != 0 => {
                let rect = &mut *(b.0 as *mut RECT);
                let d = GetDpiForWindow(h) as f32 / 96.;
                let old = self::rect(h.0 as usize);
                let min = if ((old.bottom - old.top) as f32) < 70. * d {
                    (54. * d).round() as i32
                } else {
                    (158. * d).round() as i32
                };
                if rect.bottom - rect.top < min || (min as f32) < 70. * d {
                    if (3..=5).contains(&a.0) {
                        rect.top = rect.bottom - min
                    } else {
                        rect.bottom = rect.top + min
                    }
                }
                return LRESULT(1);
            }
            WM_GETMINMAXINFO if b.0 != 0 => {
                let m = &mut *(b.0 as *mut MINMAXINFO);
                let d = GetDpiForWindow(h) as f32 / 96.;
                m.ptMinTrackSize = POINT {
                    x: (280. * d) as _,
                    y: (46. * d) as _,
                };
                return LRESULT(0);
            }
            WM_NCLBUTTONDBLCLK => return LRESULT(0),
            WM_SYSCOMMAND if a.0 & 0xfff0 == SC_MINIMIZE as usize => return LRESULT(0),
            WM_EXITSIZEMOVE => send(Event::Anchor),
            WM_WINDOWPOSCHANGING if b.0 != 0 => {
                let p = &mut *(b.0 as *mut WINDOWPOS);
                if p.hwndInsertAfter == HWND_TOP && !p.flags.contains(SWP_NOACTIVATE) {
                    p.flags |= SWP_NOZORDER;
                }
            }
            _ => (),
        }
        DefSubclassProc(h, msg, a, b)
    }
}
const TRAY: u32 = WM_APP + 82;
const ACTIVATE: u32 = WM_APP + 83;
pub fn activate_existing() {
    unsafe {
        if let Ok(h) = FindWindowW(w!("STATIC"), w!("DeskNest IPC")) {
            let _ = PostMessageW(
                Some(h),
                ACTIVATE,
                WPARAM(if std::env::args().any(|a| a == "--search") {
                    3
                } else {
                    4
                }),
                LPARAM(0),
            );
        }
    }
}
fn tray(h: HWND, op: NOTIFY_ICON_MESSAGE) -> bool {
    unsafe {
        let mut info = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: h,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: LoadImageW(
                windows::Win32::System::LibraryLoader::GetModuleHandleW(None)
                    .ok()
                    .map(Into::into),
                windows::core::PCWSTR(1 as _),
                IMAGE_ICON,
                GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()),
                GetSystemMetricsForDpi(SM_CYSMICON, GetDpiForSystem()),
                LR_SHARED,
            )
            .map(|image| HICON(image.0))
            .unwrap_or_default(),
            ..Default::default()
        };
        for (o, c) in info.szTip.iter_mut().zip("DeskNest".encode_utf16()) {
            *o = c;
        }
        Shell_NotifyIconW(op, &info).as_bool()
    }
}
// The Run key can launch us before Explorer's notification area is ready.
// Keep the host and fences alive; TaskbarCreated also starts a fresh attempt.
const TRAY_TIMER: usize = 40;
thread_local! {
    static RETRIES: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}
#[cfg(test)]
thread_local! {
    static TRAY_READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
#[cfg(test)]
pub fn tray_ready() -> bool {
    TRAY_READY.get()
}

fn register_tray(h: HWND, restart: bool) {
    unsafe {
        let _ = KillTimer(Some(h), TRAY_TIMER);
    }
    if restart {
        RETRIES.set(0);
    }
    #[cfg(test)]
    let simulate_delay = restart && std::env::var("DN_SCENARIO").as_deref() == Ok("explorer");
    #[cfg(not(test))]
    let simulate_delay = false;
    if !simulate_delay && (tray(h, NIM_ADD) || tray(h, NIM_MODIFY)) {
        #[cfg(test)]
        TRAY_READY.set(true);
        return;
    }
    let count = RETRIES.get();
    if count < 12 && unsafe { SetTimer(Some(h), TRAY_TIMER, 1500, None) } != 0 {
        RETRIES.set(count + 1);
    } else {
        message("暂时无法添加托盘图标。双击 DeskNest.exe 可重新打开设置。");
    }
}
unsafe extern "system" fn callback(
    h: HWND,
    msg: u32,
    a: WPARAM,
    b: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        match msg {
            ACTIVATE if matches!(a.0, 3 | 4) => send(if a.0 == 3 {
                Event::Search
            } else {
                Event::Settings
            }),
            TRAY if b.0 as u32 == WM_RBUTTONUP => {
                let _ = SetForegroundWindow(h);
                send(Event::Tray);
            }
            TRAY if b.0 as u32 == WM_LBUTTONUP => send(Event::Settings),
            WM_COPYDATA if b.0 != 0 => {
                let data = &*(b.0 as *const COPYDATASTRUCT);
                if !data.lpData.is_null()
                    && data.cbData <= 4_194_304
                    && let Some(items) = search::parse(std::slice::from_raw_parts(
                        data.lpData.cast(),
                        data.cbData as usize,
                    ))
                {
                    send(Event::Results(data.dwData as u32, items));
                    return LRESULT(1);
                }
            }
            WM_DISPLAYCHANGE => send(Event::Display),
            WM_TIMER if desktop_layer::timer(h, a.0) => (),
            WM_TIMER if a.0 == TRAY_TIMER => register_tray(h, false),
            _ if Some(&msg) == CREATED.get() => {
                register_tray(h, true);
                send(Event::Anchor);
            }
            _ => (),
        }
        DefSubclassProc(h, msg, a, b)
    }
}
static RECEIVER: OnceLock<usize> = OnceLock::new();
pub struct Host {
    pub id: usize,
    hooks: desktop_layer::Hooks,
}
impl Host {
    pub fn anchor(&mut self, group: &[usize]) {
        self.hooks.sync();
        desktop_layer::anchor(group);
    }
    pub fn new(tx: async_channel::Sender<Event>) -> anyhow::Result<Self> {
        unsafe {
            let _ = EVENTS.set(tx);
            let _ = CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("DeskNest IPC"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )?;
            let id = h.0 as usize;
            let _ = RECEIVER.set(id);
            SetWindowSubclass(h, Some(callback), 1, 0).ok()?;
            register_tray(h, true);
            Ok(Self {
                id,
                hooks: desktop_layer::Hooks::new(),
            })
        }
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(Some(handle(self.id)), TRAY_TIMER);
            tray(handle(self.id), NIM_DELETE);
            let _ = DestroyWindow(handle(self.id));
        }
    }
}

pub fn initial_position(occupied: &[crate::store::BoxSpec]) -> (i32, i32) {
    unsafe {
        let d = GetDpiForSystem() as f32 / 96.;
        let screen = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        choose_position(screen, d, occupied)
    }
}
fn choose_position(
    (width, height): (i32, i32),
    scale: f32,
    occupied: &[crate::store::BoxSpec],
) -> (i32, i32) {
    let px = |n: f32| (n * scale).round() as i32;
    let (dx, dy) = (px(410.), px(334.));
    let right = (width - dx - px(12.)).max(12);
    let top = px(28.);
    for col in 0..(width / dx).max(1) {
        for row in 0..((height - top - px(48.)) / dy).max(1) {
            let (x, y) = (right - col * dx, top + row * dy);
            if occupied.iter().all(|b| {
                x + dx <= b.x
                    || y + dy <= b.y
                    || x >= b.x.saturating_add(px(b.width + 16.))
                    || y >= b.y.saturating_add(px(b.height + 16.))
            }) {
                return (x, y);
            }
        }
    }
    let offset = px(36.) * (occupied.len() as i32 % 6);
    ((right - offset).max(8), top + offset)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_in_work_area() {
        assert_eq!(menu_axis(-20, 321, -1920, 0), -341);
        assert_eq!(menu_axis(320, 580, 0, 800), 220);
        assert_eq!(menu_axis(40, 300, 0, 800), 40);
        assert_eq!(menu_axis(20, 410, 0, 400), 0);
    }
    #[test]
    fn rapid_pointer_handoff() {
        for _ in 0..1000 {
            pointer_event(1, true);
            pointer_event(2, true);
            pointer_event(1, false);
            assert!(owns_pointer(2) && !owns_pointer(1));
            pointer_event(2, false);
            assert!(!owns_pointer(2));
        }
    }
    #[test]
    fn placement() {
        let screen = (2160, 1440);
        let (x, y) = choose_position(screen, 1.5, &[]);
        let first = crate::store::BoxSpec {
            id: 1,
            name: String::new(),
            mapping: None,
            x,
            y,
            width: 394.,
            height: 318.,
            folded: false,
            order: vec![],
        };
        let next = choose_position(screen, 1.5, &[first]);
        assert!(next.0 + 591 <= x || next.1 >= y + 477);
    }
}
