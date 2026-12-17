use crate::{Layout, State, confirm, native};
use anyhow::{Context as _, Result, ensure};
use gpui_kit::{App, PathPromptOptions};
use std::{
    fs::{self, File},
    io::Read,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
};
use windows::{
    Win32::{Foundation::*, Storage::FileSystem::*},
    core::HSTRING,
};

pub fn pick(cx: &mut App) {
    if cx.global::<State>().moving {
        native::message("正在移动文件，请稍后再试。");
        return;
    }
    let paths = cx.prompt_for_paths(PathPromptOptions {
        directories: true,
        files: false,
        multiple: false,
        prompt: Some("选择空文件夹".into()),
    });
    cx.spawn(async move |cx| match paths.await {
        Ok(Ok(Some(mut paths))) => {
            if let Some(dest) = paths.pop() {
                cx.update(|cx| ask(dest, cx))
            }
        }
        Ok(Err(e)) => native::message(&format!("{e:#}")),
        _ => {}
    })
    .detach();
}
fn local_ids(layout: &Layout) -> Vec<u64> {
    layout
        .boxes
        .iter()
        .filter(|b| b.mapping.is_none())
        .map(|b| b.id)
        .collect()
}
pub(super) fn ask(dest: PathBuf, cx: &mut App) {
    let layout = &cx.global::<State>().layout;
    let ids = local_ids(layout);
    let old = layout.storage_dir();
    let text = format!(
        "将 {} 个普通格及其中的文件迁至新位置？\n\n当前位置\n{}\n新位置（须为空）\n{}\n\n请关闭相关文件，迁移期间不要编辑。复制校验并保存布局后，将清理已核对的源文件。映射格和已移除格子的文件留在原处。",
        ids.len(),
        old.display(),
        dest.display()
    );
    confirm::ask("迁移收纳位置", text, cx, move |cx| {
        let s = cx.global_mut::<State>();
        if s.moving || s.layout.storage_dir() != old || local_ids(&s.layout) != ids {
            native::message("格子已变化或有其他移动操作，请重新选择。");
            return;
        }
        s.migrating = true;
        s.moving = true;
        let layout = s.layout.clone();
        cx.refresh_windows();
        let job = cx
            .background_executor()
            .spawn(async move { stage(&layout, &dest) });
        cx.spawn(async move |cx| {
            let copy = job.await;
            let result = cx.update(|cx| {
                let copy = copy?;
                let mut next = cx.global::<State>().layout.clone();
                copy.switch(&mut next)?;
                next.save()?;
                // A backup pointing at the old volume stops being useful once
                // source files retire. Keep both copies if checkpointing fails.
                let backed_up = crate::store::checkpoint().is_ok();
                cx.global_mut::<State>().layout = next;
                for view in cx.global::<State>().fences.clone().values() {
                    let _ = view.update(cx, |s, cx| s.relocate_root(cx));
                }
                anyhow::Ok((copy, backed_up))
            });
            let msg = match result {
                Err(e) => format!(
                    "迁移未完成，原位置和源文件不变。目标中可能保留部分副本，请核对后再试。\n{e:#}"
                ),
                Ok((copy, false)) => format!(
                    "已切换到 {}，但备份写入失败，原位置的所有文件均已保留。",
                    copy.to.display()
                ),
                Ok((copy, true)) => {
                    let target = copy.to.clone();
                    let old = copy.from.clone();
                    let remaining = cx
                        .background_executor()
                        .spawn(async move { copy.cleanup() })
                        .await;
                    if remaining == 0 {
                        format!("已更改收纳位置\n{}", target.display())
                    } else {
                        format!(
                            "已切换到\n{}\n\n有 {} 个文件或目录未清理，请核对原位置\n{}",
                            target.display(),
                            remaining,
                            old.display()
                        )
                    }
                }
            };
            cx.update(|cx| {
                let s = cx.global_mut::<State>();
                s.migrating = false;
                s.moving = false;
                cx.refresh_windows();
                confirm::notice(msg, cx);
            })
        })
        .detach()
    });
}

// Only paths in the snapshot may be retired, never recursively delete a source tree.
struct Staged {
    from: PathBuf,
    to: PathBuf,
    ids: Vec<u64>,
    dirs: Vec<PathBuf>,
    files: Vec<(PathBuf, Identity, Identity)>,
}
fn overlap(a: &Path, b: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let (a, b) = (lower(a), lower(b));
    a.starts_with(&b) || b.starts_with(&a)
}
fn plain(path: &Path) -> Result<fs::Metadata> {
    let m = fs::symlink_metadata(path)?;
    ensure!(
        m.file_attributes() & (FILE_ATTRIBUTE_REPARSE_POINT.0 | FILE_ATTRIBUTE_ENCRYPTED.0) == 0,
        "无法自动迁移链接、云占位符或加密文件\n{}",
        path.display()
    );
    Ok(m)
}
fn stage(layout: &Layout, dest: &Path) -> Result<Staged> {
    ensure!(
        dest.is_absolute() && plain(dest)?.is_dir(),
        "请选择本地空目录"
    );
    ensure!(fs::read_dir(dest)?.next().is_none(), "目标文件夹必须为空");
    let to = dest.canonicalize()?;
    let from = layout.storage_dir();
    let ids = local_ids(layout);
    if !ids.is_empty() {
        ensure!(
            plain(&from)?.is_dir() && !overlap(&from.canonicalize()?, &to),
            "新旧目录不能相同或互相包含"
        );
    }
    let mut copy = Staged {
        from,
        to: dest.to_owned(),
        ids,
        dirs: vec![],
        files: vec![],
    };
    let sources = copy
        .ids
        .iter()
        .map(|id| {
            let p = copy.from.join(id.to_string());
            ensure!(plain(&p)?.is_dir(), "原收纳目录不可用\n{}", p.display());
            Ok(p.canonicalize()?)
        })
        .collect::<Result<Vec<_>>>()?;
    for path in layout.boxes.iter().filter_map(|b| b.mapping.as_ref()) {
        let mapped = path
            .canonicalize()
            .with_context(|| format!("无法核对映射位置\n{}", path.display()))?;
        ensure!(
            !overlap(&mapped, &to) && !sources.iter().any(|p| overlap(p, &mapped)),
            "收纳位置与映射目录重叠，请先检查映射\n{}",
            path.display()
        );
    }
    let mut pending: Vec<PathBuf> = copy
        .ids
        .iter()
        .map(|id| PathBuf::from(id.to_string()))
        .collect();
    while let Some(rel) = pending.pop() {
        let src = copy.from.join(&rel);
        let dst = copy.to.join(&rel);
        if plain(&src)?.is_dir() {
            fs::create_dir(&dst).with_context(|| format!("无法创建目录\n{}", dst.display()))?;
            for entry in fs::read_dir(&src)? {
                pending.push(rel.join(entry?.file_name()));
            }
            copy.dirs.push(rel);
        } else {
            let (a, b) = copy_checked(&src, &dst)
                .with_context(|| format!("文件复制校验失败\n{}", src.display()))?;
            copy.files.push((rel, a, b));
        }
    }
    Ok(copy)
}
impl Staged {
    fn switch(&self, next: &mut Layout) -> Result<()> {
        ensure!(
            self.from == next.storage_dir() && self.ids == local_ids(next),
            "迁移时格子发生变化"
        );
        for b in &mut next.boxes {
            if b.mapping.is_some() {
                continue;
            }
            let old = self.from.join(b.id.to_string());
            for p in &mut b.order {
                if let Ok(suffix) = p.strip_prefix(&old) {
                    *p = self.to.join(b.id.to_string()).join(suffix);
                }
            }
        }
        next.storage = Some(self.to.clone());
        Ok(())
    }
    fn cleanup(self) -> usize {
        let mut left = 0;
        for (rel, a, b) in self.files {
            if retire(&self.from.join(&rel), &self.to.join(&rel), a, b).is_err() {
                left += 1;
            }
        }
        for dir in self.dirs.iter().rev() {
            if remove_empty_dir(&self.from.join(dir)).is_err() {
                left += 1;
            }
        }
        left
    }
}

fn remove_empty_dir(dir: &Path) -> Result<()> {
    ensure!(plain(dir)?.is_dir(), "目录已改变");
    // An empty directory can itself carry data in a named NTFS stream.
    unsafe {
        let mut data = WIN32_FIND_STREAM_DATA::default();
        match FindFirstStreamW(
            &HSTRING::from(dir),
            FindStreamInfoStandard,
            (&mut data as *mut WIN32_FIND_STREAM_DATA).cast(),
            None,
        ) {
            Ok(h) => {
                FindClose(h)?;
                anyhow::bail!("目录含数据流");
            }
            Err(e) => ensure!(e.code() == ERROR_HANDLE_EOF.to_hresult(), "{e}"),
        }
    }
    fs::remove_dir(dir)?;
    Ok(())
}

#[derive(PartialEq, Eq)]
struct Identity(u32, u32, u32, u32, u32);
fn handle(f: &File) -> HANDLE {
    HANDLE(f.as_raw_handle())
}
fn identity(f: &File) -> Result<Identity> {
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    unsafe {
        GetFileInformationByHandle(handle(f), &mut i)?;
    }
    ensure!(
        i.nNumberOfLinks == 1 && i.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
        "不支持硬链接或重解析点"
    );
    Ok(Identity(
        i.dwVolumeSerialNumber,
        i.nFileIndexHigh,
        i.nFileIndexLow,
        i.ftLastWriteTime.dwHighDateTime,
        i.ftLastWriteTime.dwLowDateTime,
    ))
}
fn locked(p: &Path, extra: u32) -> Result<File> {
    Ok(File::options()
        .access_mode(GENERIC_READ.0 | extra)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(p)?)
}
fn verify(mut a: &File, mut b: &File) -> Result<()> {
    ensure!(a.metadata()?.len() == b.metadata()?.len(), "文件长度不同");
    let (mut x, mut y) = (vec![0u8; 65536], vec![0u8; 65536]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(());
        }
        b.read_exact(&mut y[..n])?;
        ensure!(x[..n] == y[..n], "文件内容不同");
    }
}
fn copy_checked(src: &Path, dst: &Path) -> Result<(Identity, Identity)> {
    let a = locked(src, 0)?;
    let id = identity(&a)?;
    ensure!(
        !a.metadata()?.permissions().readonly(),
        "只读文件，请核对后手动处理"
    );
    unsafe {
        CopyFileW(&HSTRING::from(src), &HSTRING::from(dst), true)?;
    }
    let b = locked(dst, GENERIC_WRITE.0)?;
    b.sync_all()?;
    verify(&a, &b)?;
    Ok((id, identity(&b)?))
}
fn retire(src: &Path, dst: &Path, old: Identity, new: Identity) -> Result<()> {
    let a = locked(src, DELETE.0)?;
    let b = locked(dst, 0)?;
    ensure!(identity(&a)? == old && identity(&b)? == new, "文件已改变");
    verify(&a, &b)?;
    // Keep originals with unverified alternate streams. The delete targets
    // the same locked handle whose identity and bytes were just checked.
    unsafe {
        let mut data = WIN32_FIND_STREAM_DATA::default();
        let ptr = (&mut data as *mut WIN32_FIND_STREAM_DATA).cast();
        let stream = FindFirstStreamW(&HSTRING::from(src), FindStreamInfoStandard, ptr, None)?;
        let only_default = data
            .cStreamName
            .starts_with(windows::core::w!("::$DATA").as_wide());
        let next = FindNextStreamW(stream, ptr);
        FindClose(stream)?;
        ensure!(
            only_default && next.is_err_and(|e| e.code() == ERROR_HANDLE_EOF.to_hresult()),
            "存在未校验的数据流"
        );
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        SetFileInformationByHandle(
            handle(&a),
            FileDispositionInfo,
            (&info as *const FILE_DISPOSITION_INFO).cast(),
            size_of_val(&info) as u32,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    struct Sandbox {
        src: PathBuf,
        dst: PathBuf,
        layout: Layout,
    }
    impl Sandbox {
        fn new(name: &str) -> Result<Self> {
            let dir = format!("dn-migration-{name}-{}", std::process::id());
            let src = env::current_dir()?.join("target").join(&dir);
            let dst = env::temp_dir().join(dir);
            fs::create_dir(&src)?;
            fs::create_dir(&dst)?;
            let mut layout = Layout {
                storage: Some(src.clone()),
                boxes: vec![],
                next: 1,
                dark: true,
                opacity: 80,
                icon: 36,
                gap: 12,
                cache: 128,
            };
            layout.add(None)?;
            Ok(Self { src, dst, layout })
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.src);
            let _ = fs::remove_dir_all(&self.dst);
        }
    }
    #[test]
    fn migrate_nested_and_keep_unmanaged() -> Result<()> {
        let mut s = Sandbox::new("nested")?;
        let sub = Path::new(r"1\合同\原件.txt");
        fs::create_dir(s.src.join("1/合同"))?;
        fs::write(s.src.join(sub), vec![11; 131073])?;
        s.layout.boxes[0].order.push(s.src.join(sub));
        s.layout.add(None)?;
        fs::create_dir(s.src.join("removed"))?;
        fs::write(s.src.join("removed/left"), "left")?;
        s.layout.add(Some(s.src.join("removed")))?;
        let copy = stage(&s.layout, &s.dst)?;
        copy.switch(&mut s.layout)?;
        assert_eq!(s.layout.boxes[0].order, [s.dst.join(sub)]);
        assert_eq!(s.layout.root(&s.layout.boxes[2]), s.src.join("removed"));
        assert!(s.src.join(sub).exists());
        assert_eq!(copy.cleanup(), 0);
        assert_eq!(fs::read(s.dst.join(sub))?, vec![11; 131073]);
        assert!(!s.src.join(sub).exists());
        assert_eq!(fs::read(s.src.join("removed/left"))?, b"left");
        assert!(s.dst.join("2").is_dir());
        s.layout.add(None)?;
        assert!(s.dst.join("4").exists());
        Ok(())
    }
    #[test]
    fn reject_conflict_locked_overlap_and_link() -> Result<()> {
        let mut s = Sandbox::new("conflict")?;
        let file = s.src.join("1/a");
        fs::write(&file, "old")?;
        fs::write(s.dst.join("other"), "keep")?;
        assert!(stage(&s.layout, &s.dst).is_err());
        assert_eq!(fs::read(s.dst.join("other"))?, b"keep");
        let empty = s.dst.join("empty");
        fs::create_dir(&empty)?;
        let sub = s.src.join("1/child");
        fs::create_dir(&sub)?;
        assert!(stage(&s.layout, &sub).is_err());
        s.layout.add(Some(sub))?;
        assert!(stage(&s.layout, &empty).is_err());
        s.layout.boxes.pop();
        let lock = File::options().read(true).share_mode(0).open(&file)?;
        assert!(stage(&s.layout, &empty).is_err());
        drop(lock);
        fs::hard_link(&file, s.src.join("1/b"))?;
        assert!(copy_checked(&file, &s.dst.join("new")).is_err());
        assert_eq!(fs::read(file)?, b"old");
        Ok(())
    }
    #[test]
    fn offline_storage_does_not_fall_back() -> Result<()> {
        let mut s = Sandbox::new("missing")?;
        s.layout.storage = Some(s.src.join("missing"));
        assert!(s.layout.add(None).is_err());
        assert!(stage(&s.layout, &s.dst).is_err());
        assert_eq!(s.layout.next, 2);
        assert!(!s.src.join("missing").exists());
        Ok(())
    }
    #[test]
    fn alternate_stream_keeps_source() -> Result<()> {
        let s = Sandbox::new("stream")?;
        let file = s.src.join("1/download");
        fs::write(&file, "example")?;
        let meta = s.src.join("1/download:sample");
        fs::write(&meta, "metadata")?;
        let copy = stage(&s.layout, &s.dst)?;
        assert!(copy.cleanup() > 0);
        assert_eq!(fs::read(&meta)?, b"metadata");
        assert_eq!(fs::read(file)?, b"example");
        Ok(())
    }
    #[test]
    fn changed_files_survive_cleanup() -> Result<()> {
        let s = Sandbox::new("concurrent")?;
        for path in ["1/a", "1/b", "1/c"] {
            fs::write(s.src.join(path), b"old")?;
        }
        let copy = stage(&s.layout, &s.dst)?;
        fs::write(s.src.join("1/a"), b"new")?;
        fs::write(s.dst.join("1/b"), b"bad")?;
        fs::write(s.src.join("1/new"), b"additional")?;
        let lock = File::options()
            .read(true)
            .share_mode(0)
            .open(s.src.join("1/c"))?;
        assert!(copy.cleanup() > 0);
        drop(lock);
        for (path, v) in [
            ("1/a", "new"),
            ("1/b", "old"),
            ("1/c", "old"),
            ("1/new", "additional"),
        ] {
            assert_eq!(fs::read(s.src.join(path))?, v.as_bytes());
        }
        Ok(())
    }
}
