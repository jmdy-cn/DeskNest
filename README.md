# DeskNest

A native desktop organizer for **Windows 10 and 11 x64**, built with Rust, GPUI and Direct3D 11. Pin a folder to the desktop, browse its subfolders and open files without leaving the desktop.

**Preview · Simplified Chinese interface · [Apache-2.0](LICENSE)**

[User guide](docs/USER_GUIDE.md) · [Contributing](CONTRIBUTING.md) · [Architecture](ARCHITECTURE.md) · [Testing](TESTING.md) · [AI contributor guide](AGENTS.md)

## Choose where your files live

A *fence* is a movable, resizable desktop window. Each fence has a root directory.

| What you want | Choose | What happens on disk |
| --- | --- | --- |
| See an existing project folder | Map folder (映射文件夹) | DeskNest stores the path. Creating or removing the view leaves the directory intact. |
| Collect files in a dedicated folder | New fence (新建收纳格) | DeskNest creates a numbered directory. Confirming a drop moves the originals into the folder you are viewing. |

**A mapped fence points at real files.** Dropping into either kind of fence can move files after confirmation. Removing a fence preserves its files. See [storage and recovery](docs/USER_GUIDE.md#storage-and-recovery) before deleting application data.

## Download for Windows

Open [GitHub Releases](https://github.com/jmdy-cn/DeskNest/releases) and choose the x64 installer or the ZIP. Preview builds are unsigned. Compare the SHA-256 with the release checksums before use. The installer adds a Start menu shortcut for the current account. For the ZIP, extract the entire archive before launching `DeskNest.exe`. Both use the same default profile. Quit any running copy from the tray first.

See [installation and removal](docs/USER_GUIDE.md#installation-and-removal) for prerequisites, updates and data retention.

## Build from source

Use a Windows x64 machine with Visual Studio C++ Build Tools, the Windows SDK and [Rust stable MSVC](https://rustup.rs/). From PowerShell, run

~~~powershell
git clone https://github.com/jmdy-cn/DeskNest.git
Set-Location DeskNest
cargo build --locked --release
.\target\release\desknest.exe
~~~

A new profile opens with one empty fence. Click **+ → 映射文件夹…** and select a folder. Double-click a subfolder to enter it, use the up arrow to return and click the displayed path to open Explorer. The tray icon opens settings. For development, use a [disposable profile](CONTRIBUTING.md#run-in-isolation).

- Drag the header to move a fence, fold it with the chevron or drag its edge to resize it. Layout changes save automatically.
- Filter the current directory locally. Global search uses an optional, separately installed [Everything](https://www.voidtools.com/) instance. DeskNest builds no index.
- Adjust light or dark appearance, opacity, icon size, spacing and cache limits. Startup at sign-in is opt-in.

DeskNest uses native rendering throughout. It has no browser runtime, account, telemetry or background service of its own.

## Project status

The current build is a preview. Cross-volume folder moves and dragging files back out to Explorer are unsupported. Explorer desktop layering varies across Windows builds. See the [validation gaps](TESTING.md#manual-checks) and [versioned measurements](docs/MEASUREMENTS.md) before relying on performance figures.

To work on a change, start with the [task map](AGENTS.md#find-the-change) and [contribution workflow](CONTRIBUTING.md). Issues and pull requests are welcome in English or Chinese. Please omit private paths, filenames and desktop screenshots that reveal personal information.

## License

DeskNest's original code and documentation are available under the [Apache License 2.0](LICENSE). Dependencies and artwork retain their own licenses. See [third-party software and distribution](docs/DISTRIBUTION.md).
