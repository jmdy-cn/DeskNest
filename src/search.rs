use crate::store::Item;
use anyhow::{Result, ensure};
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows::{
    Win32::{Foundation::*, System::DataExchange::COPYDATASTRUCT, UI::WindowsAndMessaging::*},
    core::w,
};

pub fn server() -> Option<HWND> {
    unsafe {
        FindWindowW(w!("EVERYTHING_TASKBAR_NOTIFICATION"), None)
            .or_else(|_| FindWindowW(w!("EVERYTHING_TASKBAR_NOTIFICATION_(1.5a)"), None))
            .ok()
    }
}
pub fn installed() -> Option<PathBuf> {
    let mut paths = vec![];
    for key in [
        windows_registry::LOCAL_MACHINE,
        windows_registry::CURRENT_USER,
    ] {
        if let Ok(s) = key
            .open(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\Everything.exe")
            .and_then(|k| k.get_string(""))
        {
            paths.push(PathBuf::from(s.trim_matches('"')))
        }
    }
    for dir in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(p) = std::env::var_os(dir) {
            paths.push(PathBuf::from(p).join(r"Everything\Everything.exe"))
        }
    }
    paths.into_iter().find(|p| p.is_absolute() && p.is_file())
}
pub const LIMIT: usize = 200;
// Voidtools IPC v1 uses 32-bit HWND and byte offsets even on Win64.
pub fn request(reply: usize, token: u32, q: &str) -> Result<()> {
    let target = server().ok_or_else(|| anyhow::anyhow!("Everything 未运行"))?;
    let mut packet = Vec::new();
    for n in [reply as u32, token, 4, 0, LIMIT as u32] {
        packet.extend(n.to_le_bytes());
    }
    for c in q.encode_utf16().take(1024).chain([0]) {
        packet.extend(c.to_le_bytes())
    }
    let data = COPYDATASTRUCT {
        dwData: 2,
        cbData: packet.len() as u32,
        lpData: packet.as_mut_ptr().cast(),
    };
    let mut accepted = 0;
    unsafe {
        let ok = SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            WPARAM(reply),
            LPARAM(&data as *const _ as isize),
            SMTO_ABORTIFHUNG,
            1200,
            Some(&mut accepted),
        );
        ensure!(
            ok.0 != 0 && accepted != 0,
            "Everything 没有响应，请检查完整性级别或版本"
        )
    }
    Ok(())
}
pub fn parse(bytes: &[u8]) -> Option<Vec<Item>> {
    let read = |i: usize| Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?) as usize);
    let count = read(20)?;
    if count > LIMIT || bytes.len() < 28 + 12 * count {
        return None;
    }
    let string = |off: usize| -> Option<OsString> {
        if off < 28 + 12 * count || !off.is_multiple_of(2) {
            return None;
        }
        let mut v = Vec::new();
        for c in bytes.get(off..)?.as_chunks::<2>().0.iter().take(32768) {
            let u = u16::from_le_bytes([c[0], c[1]]);
            if u == 0 {
                return Some(OsString::from_wide(&v));
            }
            v.push(u)
        }
        None
    };
    (0..count)
        .map(|n| {
            let pos = 28 + n * 12;
            let mut path = PathBuf::from(string(read(pos + 8)?)?);
            path.push(string(read(pos + 4)?)?);
            if !path.is_absolute() {
                return None;
            }
            Some(Item::new(path, read(pos)? & 1 != 0))
        })
        .collect()
}
#[cfg(test)]
mod tests {
    #[test]
    fn malformed() {
        assert!(super::parse(&[0; 12]).is_none());
        assert!(super::parse(&[255; 36]).is_none());
        let mut packet = vec![0u8; 42];
        packet[20] = 1;
        packet[36] = 40;
        for offset in [0, 28, 39, 41, 42, 255] {
            packet[32] = offset;
            assert!(super::parse(&packet).is_none());
        }
        packet[20] = 201;
        assert!(super::parse(&packet).is_none());
    }
    #[test]
    fn unicode() {
        let mut b = Vec::new();
        for v in [1u32, 0, 1, 1, 0, 1, 0, 1, 40, 44] {
            b.extend(v.to_le_bytes())
        }
        for w in "家\0D:\\\0".encode_utf16() {
            b.extend(w.to_le_bytes())
        }
        assert_eq!(super::parse(&b).unwrap()[0].path.to_str(), Some("D:\\家"));
    }
}
