use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};
use windows::{
    Win32::{Foundation::*, Storage::FileSystem::*, System::Threading::*},
    core::HSTRING,
};

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct BoxSpec {
    pub id: u64,
    pub name: String,
    pub mapping: Option<PathBuf>,
    pub x: i32,
    pub y: i32,
    pub width: f32,
    pub height: f32,
    pub folded: bool,
    #[serde(default)]
    pub order: Vec<PathBuf>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Layout {
    pub boxes: Vec<BoxSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<PathBuf>,
    pub next: u64,
    pub dark: bool,
    pub opacity: u8,
    pub icon: u8,
    pub gap: u8,
    pub cache: usize,
}
pub fn home() -> PathBuf {
    env::var_os("DESKNEST_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join("DeskNest")
        })
}
impl Layout {
    pub fn storage_dir(&self) -> PathBuf {
        self.storage
            .clone()
            .unwrap_or_else(|| home().join("Storage"))
    }
    pub fn root(&self, b: &BoxSpec) -> PathBuf {
        b.mapping
            .clone()
            .unwrap_or_else(|| self.storage_dir().join(b.id.to_string()))
    }
    pub fn load() -> Result<Self> {
        let file = home().join("layout.json");
        if !file.try_exists()? {
            let mut s = Self {
                boxes: vec![],
                storage: None,
                next: 1,
                dark: true,
                opacity: 94,
                icon: 36,
                gap: 12,
                cache: 128,
            };
            s.add(None)?;
            s.save()?;
            return Ok(s);
        }
        Self::decode(&fs::read(file)?)
    }
    fn decode(bytes: &[u8]) -> Result<Self> {
        let layout: Self = serde_json::from_slice(bytes)
            .context("布局文件损坏。请从 layout.bak 恢复，未覆盖当前配置。")?;
        let mut ids = std::collections::HashSet::new();
        ensure!(
            layout.next > 0
                && layout.storage.as_ref().is_none_or(|p| p.is_absolute())
                && (16..=1024).contains(&layout.cache)
                && (16..=96).contains(&layout.icon)
                && layout.opacity <= 100
                && layout.boxes.iter().all(|b| ids.insert(b.id)
                    && b.id > 0
                    && b.id < layout.next
                    && (240.0..=16384.0).contains(&b.width)
                    && (100.0..=16384.0).contains(&b.height)
                    && b.mapping.as_ref().is_none_or(|p| p.is_absolute())),
            "布局数据无效"
        );
        Ok(layout)
    }
    pub fn add(&mut self, mapping: Option<PathBuf>) -> Result<BoxSpec> {
        if let Some(p) = &mapping {
            ensure!(p.is_absolute() && p.is_dir(), "目录不可访问")
        }
        let name = mapping.as_ref().map(|p| label(p)).unwrap_or_else(|| {
            if self.boxes.is_empty() {
                "收纳箱".into()
            } else {
                format!("收纳箱 {}", self.next)
            }
        });
        let (x, y) = crate::native::initial_position(&self.boxes);
        ensure!(self.next > 0 && self.next < u64::MAX, "布局编号超出范围");
        let mut b = BoxSpec {
            id: self.next,
            name,
            mapping,
            x,
            y,
            width: 394.,
            height: 318.,
            folded: false,
            order: vec![],
        };
        if b.mapping.is_none() {
            if self.storage.is_some() {
                ensure!(
                    self.storage_dir().is_dir(),
                    "收纳位置不可用，请检查磁盘连接"
                )
            } else {
                fs::create_dir_all(self.storage_dir())?;
            }
            loop {
                match fs::create_dir(self.root(&b)) {
                    Ok(()) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        ensure!(b.id < u64::MAX - 1, "布局编号超出范围");
                        b.id += 1
                    }
                    Err(e) => return Err(e.into()),
                }
            }
        }
        self.next = b.id + 1;
        self.boxes.push(b.clone());
        Ok(b)
    }
    pub fn save(&self) -> Result<()> {
        persist(&home(), self)
    }
}
pub fn checkpoint() -> Result<()> {
    let dir = home();
    fs::copy(dir.join("layout.json"), dir.join("layout.bak"))?;
    fs::OpenOptions::new()
        .write(true)
        .open(dir.join("layout.bak"))?
        .sync_all()?;
    Ok(())
}
fn persist(dir: &Path, s: &Layout) -> Result<()> {
    let tmp = dir.join("layout.tmp");
    let live = dir.join("layout.json");
    let bytes = serde_json::to_vec_pretty(s)?;
    if live.try_exists()? && fs::read(&live)? == bytes {
        return Ok(());
    }
    let mut f = fs::File::create(&tmp)?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    drop(f);
    if live.try_exists()? {
        fs::copy(&live, dir.join("layout.bak"))?;
    }
    unsafe {
        MoveFileExW(
            &HSTRING::from(tmp.as_path()),
            &HSTRING::from(live.as_path()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )?
    }
    Ok(())
}
pub fn label(p: &Path) -> String {
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}
#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    pub name: String,
    pub dir: bool,
}
impl Item {
    pub fn new(path: PathBuf, dir: bool) -> Self {
        Self {
            name: label(&path),
            path,
            dir,
        }
    }
}
pub fn entries(p: &Path, order: &[PathBuf]) -> Result<Vec<Item>> {
    use std::os::windows::fs::MetadataExt;
    let mut items = Vec::new();
    for entry in fs::read_dir(p)? {
        let e = entry?;
        if let Ok(m) = e.metadata() {
            if m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0 {
                continue;
            }
            items.push(Item::new(e.path(), m.is_dir()));
        }
    }
    let ranks: std::collections::HashMap<_, _> =
        order.iter().enumerate().map(|(i, p)| (p, i)).collect();
    items.sort_by_cached_key(|e| {
        (
            ranks.get(&e.path).copied().unwrap_or(usize::MAX),
            !e.dir,
            e.name.to_lowercase(),
        )
    });
    Ok(items)
}
pub fn relocate(from: &Path, to: &Path) -> Result<()> {
    use std::os::windows::fs::MetadataExt;
    ensure!(
        from.is_absolute() && to.is_absolute() && to.is_dir(),
        "路径无效"
    );
    let dst = to.join(from.file_name().context("不能移动磁盘根目录")?);
    let meta = from.symlink_metadata()?;
    ensure!(
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
        "请用资源管理器处理重解析点"
    );
    ensure!(!dst.try_exists()?, "目标中已有同名项目，已跳过");
    if meta.is_dir() {
        ensure!(
            !to.canonicalize()?.starts_with(from.canonicalize()?),
            "不能移动到自身或子目录"
        )
    }
    // No REPLACE_EXISTING. Windows refuses cross-volume directory moves.
    let flags = if meta.is_dir() {
        MOVEFILE_WRITE_THROUGH
    } else {
        MOVEFILE_COPY_ALLOWED | MOVEFILE_WRITE_THROUGH
    };
    unsafe { MoveFileExW(&HSTRING::from(from), &HSTRING::from(dst.as_path()), flags) }
        .context("移动失败，请检查权限、文件占用或跨盘目录限制")?;
    if from.try_exists()? {
        bail!("已复制，但源文件仍存在，请手动核对")
    }
    Ok(())
}

// The Arc keeps the kernel event alive until both SetEvent and the wait have returned.
struct Signal(HANDLE);
unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}
impl Drop for Signal {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub struct Watch(Arc<Signal>);
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.0.0);
        }
    }
}
impl Watch {
    pub fn start(path: PathBuf) -> Result<(Self, async_channel::Receiver<()>)> {
        let stop = Arc::new(Signal(unsafe { CreateEventW(None, true, false, None)? }));
        let watch = Watch(stop.clone());
        let (tx, rx) = async_channel::bounded(1);
        std::thread::Builder::new()
            .name("directory".into())
            .spawn(move || unsafe {
                let Ok(handle) = FindFirstChangeNotificationW(
                    &HSTRING::from(path.as_path()),
                    false,
                    FILE_NOTIFY_CHANGE_FILE_NAME
                        | FILE_NOTIFY_CHANGE_DIR_NAME
                        | FILE_NOTIFY_CHANGE_ATTRIBUTES
                        | FILE_NOTIFY_CHANGE_LAST_WRITE,
                ) else {
                    return;
                };
                let _ = tx.try_send(());
                while WaitForMultipleObjects(&[stop.0, handle], false, INFINITE).0 == 1 {
                    if FindNextChangeNotification(handle).is_err() {
                        break;
                    }
                    let _ = tx.try_send(());
                }
                let _ = FindCloseChangeNotification(handle);
            })?;
        Ok((watch, rx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_layout_and_invalid_fields() -> Result<()> {
        let old = serde_json::json!({"boxes":[],"next":1,"dark":true,"opacity":94,"icon":36,"gap":12,"cache":128});
        let decode = |v: &serde_json::Value| Layout::decode(&serde_json::to_vec(v).unwrap());
        assert_eq!(decode(&old)?.storage_dir(), home().join("Storage"));
        for (key, val) in [
            ("next", serde_json::json!(0)),
            ("storage", serde_json::json!("relative")),
            ("opacity", serde_json::json!(101)),
            ("cache", serde_json::json!(0)),
        ] {
            let mut bad = old.clone();
            bad[key] = val;
            assert!(decode(&bad).is_err());
        }
        let mut duplicate = decode(&old)?;
        let b = duplicate.add(Some(env::temp_dir()))?;
        duplicate.boxes.push(b);
        assert!(Layout::decode(&serde_json::to_vec(&duplicate)?).is_err());
        assert!(Layout::decode(b"{").is_err());
        Ok(())
    }
    #[test]
    fn watcher_shutdown() -> Result<()> {
        let root = env::temp_dir().join(format!("DeskNest-watch-{}", std::process::id()));
        fs::create_dir(&root)?;
        let mut channels = vec![];
        for _ in 0..32 {
            let (watch, rx) = Watch::start(root.clone())?;
            rx.recv_blocking()?;
            drop(watch);
            channels.push(rx);
        }
        for _ in 0..200 {
            if channels.iter().all(|r| r.is_closed()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(channels.iter().all(|r| r.is_closed()));
        fs::remove_dir(root)?;
        Ok(())
    }
    #[test]
    fn cross_volume_and_lock() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let root = env::current_dir()?
            .join("target")
            .join(format!("move-{}", std::process::id()));
        let target = env::temp_dir().join(format!("cross-{}", std::process::id()));
        fs::create_dir(&root)?;
        fs::create_dir(&target)?;
        let file = root.join("locked.txt");
        fs::write(&file, b"safe")?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)?;
        assert!(relocate(&file, &target).is_err());
        drop(lock);
        assert_eq!(fs::read(&file)?, b"safe");
        relocate(&file, &target)?;
        assert!(!file.exists());
        assert_eq!(fs::read(target.join("locked.txt"))?, b"safe");
        if root.components().next() != target.components().next() {
            let d = root.join("folder");
            fs::create_dir(&d)?;
            fs::write(d.join("test"), b"test")?;
            assert!(relocate(&d, &target).is_err());
            assert!(d.join("test").exists());
        }
        fs::remove_dir_all(root)?;
        fs::remove_dir_all(target)?;
        Ok(())
    }
    #[test]
    fn sort_and_invalid_path() -> Result<()> {
        let dir = env::temp_dir().join(format!("DeskNest-order-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let folder = dir.join("子目录");
        fs::create_dir(&folder)?;
        let doc = dir.join("file.txt");
        fs::write(&doc, b"safe")?;
        assert!(entries(&dir, &[])?[0].dir);
        assert_eq!(entries(&dir, std::slice::from_ref(&doc))?[0].path, doc);
        assert!(relocate(&doc, &dir.join("missing")).is_err());
        assert_eq!(fs::read(&doc)?, b"safe");
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn isolated_files() -> Result<()> {
        let root = env::temp_dir().join(format!("DeskNest-test-{}", std::process::id()));
        fs::create_dir(&root)?;
        let target = root.join("target");
        fs::create_dir(&target)?;
        let file = root.join("文档.txt");
        fs::write(&file, b"old")?;
        let (watch, rx) = Watch::start(target.clone())?;
        rx.recv_blocking()?;
        relocate(&file, &target)?;
        rx.recv_blocking()?;
        drop(watch);
        fs::write(&file, b"new")?;
        assert!(relocate(&file, &target).is_err());
        assert_eq!(fs::read(&file)?, b"new");
        assert_eq!(fs::read(target.join("文档.txt"))?, b"old");
        assert!(relocate(&target, &target).is_err());
        let mut s = Layout {
            boxes: vec![],
            storage: None,
            next: 1,
            dark: true,
            opacity: 80,
            icon: 32,
            gap: 10,
            cache: 64,
        };
        s.add(Some(target.clone()))?;
        persist(&root, &s)?;
        s.boxes.clear();
        persist(&root, &s)?;
        persist(&root, &s)?; // An unchanged shutdown flush must preserve the previous revision.
        assert_eq!(entries(&target, &[])?.len(), 1);
        assert_eq!(
            serde_json::from_slice::<Layout>(&fs::read(root.join("layout.bak"))?)?
                .boxes
                .len(),
            1
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
