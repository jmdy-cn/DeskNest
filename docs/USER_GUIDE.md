# Using DeskNest

[Project home](https://github.com/jmdy-cn/DeskNest) · [Testing](https://github.com/jmdy-cn/DeskNest/blob/main/TESTING.md)

The UI is currently in Simplified Chinese. This guide pairs common labels with their English meanings.

## Installation and removal

Use an up-to-date x64 Windows 10 or 11 system. If Windows reports a missing `VCRUNTIME140.dll`, install the [Microsoft Visual C++ x64 runtime](https://aka.ms/vs/17/release/vc_redist.x64.exe) from Microsoft.

- **Installer** — Run the setup EXE. DeskNest installs to `%LOCALAPPDATA%\Programs\DeskNest` for your account and adds a Start menu shortcut. It leaves startup preferences unchanged.
- **ZIP** — Extract all files to a fresh folder and run `DeskNest.exe`. The ZIP skips installation. The default data location is shared with the installed copy.
- **Switch or update** — Quit from the tray first. For this preview, uninstall the previous installed version before running setup. Setup refuses to replace an existing directory or shortcut. Preserve any unexpected files. After moving between copies, review the startup path in settings.
- **Uninstall** — Quit DeskNest and use Windows Settings → Apps to uninstall. The uninstaller removes its own program files and a matching sign-in command. Layouts, ordinary storage, mapped directories and other files remain. For a ZIP copy, turn off its sign-in option before removing its program files.

## Your first fence

Choose **+ → 映射文件夹…** (map folder) to browse a folder where it already lives. Choose **新建收纳格** (new fence) for a separate folder managed by DeskNest. A new profile starts with one empty ordinary fence.

| Action | How |
| --- | --- |
| Move, resize or fold | Drag the header, drag an edge, or click the chevron. Drag the thin right-hand scrollbar to jump through a long folder. |
| Browse | Double-click a folder. Use the up arrow to return toward the root. Click the path to open Explorer. |
| Open or locate a file | Double-click to open. Right-click and choose 在资源管理器中显示 to select it in Explorer. |
| Find a name in this folder | Choose 筛选当前目录… (filter). Click the filter label to clear it. This searches one level. |
| Rename or remove | Open **…** and choose 重命名格子… or 移除格子…. Renaming only changes the label. Removing preserves the displayed root on disk. |
| Reopen settings or quit | Click the tray icon for 设置. Right-click it and choose 退出 DeskNest to quit. With no fences left, the tray still works. |

Within the same unfiltered directory, drag one item onto another to change its display order. Dropping from Explorer or another fence can move real files into the **current subdirectory**. Check the full destination and item count before confirming. The prompt lists up to five sources. Existing names are skipped. A batch can partially succeed and has no undo. Use Explorer for cross-volume directories, reparse points or moving items out to other applications.

## Settings and search

- **设置** includes light and dark themes, opacity, spacing, layout reset and icon sizes of 28, 36, 44 or 52 logical pixels. Windows scaling determines the requested physical resolution. A low-resolution source can still look soft.
- **每格图标缓存** sets a per-fence in-memory entry limit. It does not change where documents live.
- **开机自启** launches DeskNest after the current user signs in. If the registered copy lives elsewhere, quit the old instance first. Launch the intended executable, review the path and choose **改用当前程序**. Windows Startup Apps can separately disable a registered command.
- **全局搜索** uses a local [Everything](https://www.voidtools.com/downloads/) client for name and path queries. Start the client and choose **重新连接** if needed. Select a result to open it, locate it in Explorer or map a folder. Up to 200 results appear. No installation is required for ordinary fences.

The executable accepts `--settings` and `--search`. A second launch can activate the existing copy.

## Storage and recovery

The default profile is `%LOCALAPPDATA%\DeskNest`. It holds `layout.json`, a previous `layout.bak` when available and the default `Storage\<id>` directories. **These directories contain real documents.** Inspect them before uninstalling, cleaning up or resetting a profile. A layout backup contains paths and settings only.

### Change the ordinary storage location

Back up important files first. Close editors and reserve space for a complete second copy. In **设置 → 普通格收纳位置 → 更改位置…**, select an empty local folder outside the old storage tree and all mappings. Review the destination and number of fences. Keep both drives connected until completion.

Only active ordinary fences move. Their IDs remain stable. New ordinary fences use the new root. Mapped folders, previously removed fences and the configuration files stay where they are.

| Symptom | Safest next step |
| --- | --- |
| Migration stopped before switching | Inspect both roots. The destination may contain partial copies. Resolve conflicts or locks and retry with a fresh empty folder. |
| DeskNest switched but some originals remain | Verify the active layout, backup and both copies. Keep unverified sources, including files with extra NTFS streams. |
| A drive went offline | Reconnect it and choose **… → 刷新**. Check the root path before moving anything. |
| The process stopped during a move | Inspect both directories item by item. A failed batch can contain completed moves. |
| The layout will not load | Quit DeskNest. Back up the profile and both storage locations. Inspect `layout.bak` for the correct roots before restoring a copy as `layout.json`. Keep the damaged file for diagnosis. |
| You removed a fence by mistake | Use **映射文件夹…** on the retained directory shown in the removal dialog. This creates a mapped view. |

If reporting an issue, share a synthetic reproduction. A layout, a crash log or a screenshot may expose personal information.
