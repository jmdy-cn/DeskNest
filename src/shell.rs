use crate::native;
use anyhow::{Context, Result, ensure};
use std::{
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    Win32::{
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HSTRING, PCWSTR, w},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Open,
    Reveal,
}

pub fn open(path: &Path) {
    dispatch(Action::Open, path)
}
pub fn reveal(path: &Path) {
    dispatch(Action::Reveal, path)
}

// Shell extensions may pump messages before the call returns. Even GPUI's
// deferred callbacks still hold the App borrow, so never call Shell on that thread.
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
struct Slot;
impl Drop for Slot {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::Relaxed);
    }
}
fn dispatch(action: Action, path: &Path) {
    if IN_FLIGHT
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
            (n < 4).then_some(n + 1)
        })
        .is_err()
    {
        native::message("系统仍在处理打开请求，请稍后重试。");
        return;
    }
    let slot = Slot;
    let path = path.to_owned();
    if let Err(e) = std::thread::Builder::new()
        .name("DeskNest Shell".into())
        .spawn(move || {
            let _slot = slot;
            let result = execute(action, &path);
            #[cfg(test)]
            if let Some(tx) = REPORT.get() {
                if let Err(e) = &result {
                    eprintln!("{e:#}");
                }
                let _ = tx.send((
                    action,
                    path.clone(),
                    std::thread::current().id(),
                    result.is_ok(),
                ));
            }
            if let Err(e) = result {
                native::message(&format!(
                    "{}\n{}\n{e:#}",
                    match action {
                        Action::Open => "无法打开项目",
                        Action::Reveal => "无法在资源管理器中定位",
                    },
                    path.display()
                ));
            }
        })
    {
        native::message(&format!("无法启动系统操作\n{e}"));
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
fn execute(action: Action, path: &Path) -> Result<()> {
    if path.is_absolute() {
        ensure!(path.try_exists()?, "路径已失效，请刷新后重试。");
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
            .ok()
            .context("系统组件初始化失败")?;
        let _apartment = Apartment;
        // Explorer's PIDL parser does not accept all separators that Win32
        // file APIs tolerate. Preserve URLs and non-Unicode path components.
        let name = if path.is_absolute() {
            use std::os::windows::ffi::OsStrExt;
            let units: Vec<_> = path
                .as_os_str()
                .encode_wide()
                .map(|c| if c == b'/' as u16 { b'\\' as u16 } else { c })
                .collect();
            HSTRING::from_wide(&units)
        } else {
            HSTRING::from(path)
        };
        match action {
            Action::Open => {
                // This short-lived STA has no message loop after launch.
                let mut info = SHELLEXECUTEINFOW {
                    cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                    fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                    lpVerb: w!("open"),
                    lpFile: PCWSTR(name.as_ptr()),
                    nShow: SW_SHOWNORMAL.0,
                    ..Default::default()
                };
                ShellExecuteExW(&mut info)?;
            }
            Action::Reveal => {
                let pidl = ILCreateFromPathW(&name);
                ensure!(!pidl.is_null(), "系统无法解析路径");
                let result = SHOpenFolderAndSelectItems(pidl, None, 0);
                ILFree(Some(pidl));
                result?;
            }
        }
    }
    Ok(())
}
#[cfg(test)]
pub type Report = (Action, std::path::PathBuf, std::thread::ThreadId, bool);
#[cfg(test)]
pub static REPORT: std::sync::OnceLock<std::sync::mpsc::Sender<Report>> =
    std::sync::OnceLock::new();
