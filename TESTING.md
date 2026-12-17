# Testing DeskNest

Run commands from the repository root in PowerShell on Windows x64. Follow [the build guide](CONTRIBUTING.md#set-up-windows) first. Keep synthetic fixtures separate from your desktop, cloud folders and existing profiles.

## Standard checks

~~~powershell
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
cargo build --locked --release
~~~

The default suite includes real Windows file operations in temporary folders, an isolated registry key, hidden native windows and Shell icon queries. Some fixtures use `target` in the checkout and others use the system temp directory. Cross-volume assertions run only when these are on different volumes. To cover that branch, place the checkout on another local NTFS drive.

## Interactive desktop tests

Run from a signed-in Windows desktop. These tests launch isolated child processes, use temporary profiles and a test-only mutex, and run serially. The Explorer case opens a real Explorer window and selects a test file. Do not run it during a presentation.

~~~powershell
cargo test --locked --release _lifecycle -- --ignored --test-threads=1 --nocapture
~~~

Replace `_lifecycle` with one of the following names for a focused run. The internal `desktop_child` helper is launched by the parent and provides no coverage on its own.

| Test | Regression to watch |
| --- | --- |
| `removal_lifecycle` | Cancellation and failed saves preserve the view. Removing the last fence leaves the tray usable. Confirmed moves, migration and folding preserve the expected data. |
| `explorer_lifecycle` | Menu actions dispatch to Shell outside the UI thread. Failed paths and delayed tray registration leave the app responsive. |
| `hover_lifecycle` | Rapid pointer handoffs and late leave notifications keep a single hover owner. |
| `scroll_lifecycle` | Dragging the thumb scrolls without dragging a file. Reverse wheel input, DPI-sized icon refresh and filtering still work. |

A failed run can leave a fixture directory for inspection. Verify that it belongs to the test process before cleanup. Redact all paths before sharing diagnostics.

## Manual checks

These scenarios still need human observation on the target Windows build. Record which ones you actually tested.

| Area | Procedure and expected result |
| --- | --- |
| Desktop order | Place two fences behind an app. Alternate Win+D and the taskbar's Show desktop button. Check for a flash, focus theft or a fence left above the app. Repeat across displays. |
| Shell recovery | In a disposable Windows session, restart Explorer and check tray recovery, z-order and context menus. Verify startup with a disposable account. |
| Visual quality | At 100%, 150% and 200%, inspect light and dark themes, shortcut edges, long names, scrolling and the resize strip. Move across monitors with different DPI. |
| File safety | Map a synthetic folder, browse into a subdirectory and drop from Explorer and another fence. Cancel first. Then confirm. Check both paths and bytes, including duplicate names and locked files. |
| Recovery | In an isolated profile, simulate a locked layout, offline storage, an unwritable destination and an interrupted migration. Verify the surviving roots before retrying. |
| Everything | Check with no client, a stopped client and a running client. Change queries quickly, open and reveal a result, then map a result folder. A late result must not replace a newer query. |

Physical input, sleep and resume, disk exhaustion, power failure, long-running resource growth and third-party Shell extensions need separate coverage. See [measurements](docs/MEASUREMENTS.md) for the distinction between measured, simulated and untested behavior.
