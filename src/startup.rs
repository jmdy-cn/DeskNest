use anyhow::{Context, Result, ensure};
use std::path::Path;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_registry::{CURRENT_USER, Key};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "DeskNest";

#[derive(Debug, PartialEq)]
pub enum Registration {
    Off,
    Current,
    Other(String),
}

fn read(value: windows_registry::Result<String>, exe: &Path) -> Result<Registration> {
    match value {
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(Registration::Off),
        Err(e) => Err(e.into()),
        Ok(v)
            if v.trim()
                .trim_matches('"')
                .eq_ignore_ascii_case(exe.to_str().context("程序路径无法编码")?) =>
        {
            Ok(Registration::Current)
        }
        Ok(v) => Ok(Registration::Other(v)),
    }
}
pub fn registration() -> Result<Registration> {
    read(
        CURRENT_USER.open(RUN).and_then(|k| k.get_string(NAME)),
        &std::env::current_exe()?,
    )
}
pub fn set(enabled: bool) -> Result<()> {
    update(
        &CURRENT_USER.create(RUN)?,
        &std::env::current_exe()?,
        enabled,
    )
}
fn update(key: &Key, exe: &Path, enabled: bool) -> Result<()> {
    write_registration(key, exe, enabled, None)
}

pub fn use_current(previous: &str) -> Result<()> {
    let key = CURRENT_USER.options().read().write().open(RUN)?;
    write_registration(&key, &std::env::current_exe()?, true, Some(previous))
}

fn write_registration(key: &Key, exe: &Path, enabled: bool, previous: Option<&str>) -> Result<()> {
    let before = read(key.get_string(NAME), exe)?;
    if let Some(previous) = previous {
        ensure!(
            matches!(&before,Registration::Other(command) if command==previous),
            "自启项已变化，请重新核对后再试。"
        );
    }
    let desired = if enabled {
        Registration::Current
    } else {
        Registration::Off
    };
    if before == desired {
        return Ok(());
    }
    if enabled {
        ensure!(
            before == Registration::Off || previous.is_some(),
            "已登记其他程序，请在设置中选择“改用当前程序”。"
        );
        let command = format!("\"{}\"", exe.to_str().context("程序路径无法编码")?);
        ensure!(
            command.encode_utf16().count() <= 260,
            "程序路径太长，请移到较短的路径再开启自启。"
        );
        key.set_string(NAME, command)?;
    } else {
        key.remove_value(NAME)?;
    }
    ensure!(
        read(key.get_string(NAME), exe)? == desired,
        "未能确认自启设置，请检查 Windows 启动应用。"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_registration() -> Result<()> {
        // The test never touches the real Run key, even on an assertion failure.
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path = format!(r"Software\DeskNestTest-{}-{unique}", std::process::id());
        assert!(CURRENT_USER.open(&path).is_err());
        let k = CURRENT_USER
            .options()
            .volatile()
            .read()
            .write()
            .create()
            .open(&path)?;
        let exe = Path::new(r"D:\测试 目录\DeskNest.exe");
        update(&k, exe, true)?;
        update(&k, exe, true)?;
        assert_eq!(k.get_string(NAME)?, format!("\"{}\"", exe.display()));
        let other = Path::new(r"D:\old\DeskNest.exe");
        assert!(matches!(
            read(k.get_string(NAME), other)?,
            Registration::Other(_)
        ));
        assert!(update(&k, other, true).is_err());
        let previous = k.get_string(NAME)?;
        assert!(write_registration(&k, other, true, Some("stale")).is_err());
        assert_eq!(k.get_string(NAME)?, previous);
        write_registration(&k, other, true, Some(&previous))?;
        assert_eq!(read(k.get_string(NAME), other)?, Registration::Current);
        assert_eq!(k.get_string(NAME)?, format!("\"{}\"", other.display()));
        update(&k, exe, false)?;
        update(&k, exe, false)?;
        assert!(update(&k, Path::new(&"x".repeat(260)), true).is_err());
        assert_eq!(read(k.get_string(NAME), exe)?, Registration::Off);
        drop(k);
        CURRENT_USER.remove_tree(&path)?;
        assert!(CURRENT_USER.open(path).is_err());
        Ok(())
    }
}
