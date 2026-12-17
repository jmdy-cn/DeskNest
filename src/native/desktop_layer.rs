use super::*;
use std::cell::Cell;

const RETRY: usize = 39;
const CHECKS_MS: [u32; 4] = [12, 26, 65, 190];
thread_local! {
    static STEP: Cell<usize> = const {Cell::new(0)};
    static FRONT: Cell<bool> = const {Cell::new(false)};
    static QUEUED: Cell<bool> = const {Cell::new(false)};
    static WATCHING: Cell<bool> = const {Cell::new(false)};
}

fn shell_front(d: HWND) -> bool {
    unsafe {
        let active = GetForegroundWindow();
        !active.is_invalid() && (active == d || active == GetShellWindow())
    }
}

fn queue() {
    if !QUEUED.get()
        && EVENTS
            .get()
            .is_some_and(|tx| tx.try_send(Event::Anchor).is_ok())
    {
        QUEUED.set(true);
    }
}

fn check_after(h: HWND, index: usize) {
    unsafe {
        let _ = KillTimer(Some(h), RETRY);
        if let Some(&delay) = CHECKS_MS.get(index) {
            STEP.set(index + 1);
            SetTimer(Some(h), RETRY, delay, None);
        }
    }
}

pub(super) fn timer(h: HWND, id: usize) -> bool {
    if id != RETRY {
        return false;
    }
    queue();
    check_after(h, STEP.get());
    true
}

// Shell foreground and z-order notifications arrive independently. Keep
// WinEvent callbacks free of GPUI borrows and coalesce bursts from Explorer.
unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let Some(&receiver) = RECEIVER.get() else {
        return;
    };
    if event == EVENT_OBJECT_REORDER {
        if FRONT.get() || unsafe { GetForegroundWindow() == GetShellWindow() } {
            queue();
        }
        return;
    }
    let front = !h.is_invalid() && (h == unsafe { GetShellWindow() } || Some(h) == desktop());
    if FRONT.replace(front) || front {
        queue();
        check_after(handle(receiver), 0);
    }
}

pub(super) struct Hooks {
    foreground: HWINEVENTHOOK,
    reorder: HWINEVENTHOOK,
    pid: u32,
}
impl Hooks {
    pub fn new() -> Self {
        let foreground = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        WATCHING.set(!foreground.is_invalid());
        let mut hooks = Self {
            foreground,
            reorder: Default::default(),
            pid: 0,
        };
        hooks.sync();
        hooks
    }
    pub fn sync(&mut self) {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
            if self.pid == pid && !self.reorder.is_invalid() {
                return;
            }
            if !self.reorder.is_invalid() {
                let _ = UnhookWinEvent(self.reorder);
            }
            self.pid = pid;
            self.reorder = if pid == 0 {
                Default::default()
            } else {
                SetWinEventHook(
                    EVENT_OBJECT_REORDER,
                    EVENT_OBJECT_REORDER,
                    None,
                    Some(changed),
                    pid,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
        }
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        WATCHING.set(false);
        for hook in [self.foreground, self.reorder] {
            if !hook.is_invalid() {
                unsafe {
                    let _ = UnhookWinEvent(hook);
                }
            }
        }
    }
}

fn topmost(h: HWND) -> bool {
    !h.is_invalid() && unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}
fn insert(h: HWND, after: HWND) {
    unsafe {
        let _ = SetWindowPos(
            h,
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}
fn previous(h: HWND) -> HWND {
    unsafe { GetWindow(h, GW_HWNDPREV).unwrap_or(HWND_TOP) }
}

// Avoid rotating multiple fences around the desktop on every notification.
fn adjacent(h: HWND, desktop: HWND, group: &[usize]) -> bool {
    let mut cur = desktop;
    for _ in 0..group.len() {
        cur = previous(cur);
        if cur == h {
            return true;
        }
        if !group.contains(&(cur.0 as usize)) {
            break;
        }
    }
    false
}

fn arrange(group: &[usize], d: Option<HWND>, front: bool, still_front: impl Fn(HWND) -> bool) {
    for &id in group {
        let h = handle(id);
        unsafe {
            if !IsWindow(Some(h)).as_bool() {
                continue;
            }
            if IsIconic(h).as_bool() {
                let _ = ShowWindowAsync(h, SW_SHOWNOACTIVATE);
            }
        }
        if !front && topmost(h) {
            insert(h, HWND_NOTOPMOST);
        }
        let Some(d) = d else {
            insert(h, HWND_BOTTOM);
            continue;
        };
        if adjacent(h, d, group) {
            continue;
        }
        let prev = previous(d);
        insert(h, if topmost(prev) { HWND_TOP } else { prev });
        // A raised shell can reject ordinary Z-order changes even on success.
        // Use the upper band only when still covered and the shell owns focus.
        if front && WATCHING.get() && !adjacent(h, d, group) && still_front(d) && covered(h, d) {
            insert(h, HWND_TOPMOST);
            if !still_front(d) {
                insert(h, HWND_NOTOPMOST);
            }
        }
    }
}

fn covered(h: HWND, d: HWND) -> bool {
    let mut cur = h;
    for _ in 0..128 {
        cur = previous(cur);
        if cur == d {
            return true;
        }
        if cur.is_invalid() {
            break;
        }
    }
    false
}

pub(crate) fn anchor(group: &[usize]) {
    QUEUED.set(false);
    let d = desktop();
    let front = d.is_some_and(shell_front);
    FRONT.set(front);
    arrange(group, d, front, shell_front);
}

#[cfg(test)]
mod tests {
    use super::*;

    // Hidden test-owned native windows model an Explorer raise without
    // moving the user's actual shell or activating a single real window.
    #[test]
    fn desktop_raise_and_restore() {
        let make = || unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("DeskNest layer test"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .unwrap()
        };
        let [shell, a, b, app] = std::array::from_fn(|_| make());
        let group = [a.0 as usize, b.0 as usize];
        WATCHING.set(true);
        for _ in 0..20 {
            insert(shell, HWND_TOP);
            arrange(&group, Some(shell), true, |_| true);
            assert!(adjacent(a, shell, &group) && adjacent(b, shell, &group));
            let order = previous(shell);
            arrange(&group, Some(shell), true, |_| true);
            assert_eq!(previous(shell), order);
            insert(shell, HWND_TOPMOST);
            arrange(&group, Some(shell), true, |_| true);
            assert!(topmost(a) && topmost(b));
            assert!(!covered(a, shell) && !covered(b, shell));
            insert(shell, HWND_NOTOPMOST);
            insert(app, HWND_TOP);
            arrange(&group, Some(shell), false, |_| false);
            assert!(!topmost(a) && !topmost(b));
            assert!(covered(a, app) && covered(b, app));
            assert!(adjacent(a, shell, &group) && adjacent(b, shell, &group));
        }
        WATCHING.set(false);
        for h in [shell, a, b, app] {
            unsafe {
                DestroyWindow(h).unwrap();
            }
        }
    }
}
