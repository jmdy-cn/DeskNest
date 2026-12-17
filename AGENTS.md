# Working on DeskNest

DeskNest is a Windows desktop file organizer. Files in a fence may be the user's only copy. Start with the relevant row below, then read the corresponding contract in [ARCHITECTURE.md](ARCHITECTURE.md). The app UI is Simplified Chinese. Write developer documentation in English.

## Find the change

| Task | Start here | Verify |
| --- | --- | --- |
| Boot, quit, single instance, save timing | [main.rs](src/main.rs), [native.rs](src/native.rs) | Last-fence removal, tray reopen |
| Win+D, Explorer, DPI, window placement | [desktop_layer.rs](src/native/desktop_layer.rs), [native.rs](src/native.rs) | `desktop_raise_and_restore` and real shell checks |
| Grid, scrolling, hover, icon quality | [fence.rs](src/fence.rs), [icons.rs](src/icons.rs), [surface.rs](src/surface.rs) | `scroll_lifecycle` and `hover_lifecycle` |
| File actions and modal flows | [menu.rs](src/menu.rs), [confirm.rs](src/confirm.rs), [shell.rs](src/shell.rs) | `explorer_lifecycle` with an interactive desktop |
| Mapping, persistence, watchers, file moves | [store.rs](src/store.rs), [fence.rs](src/fence.rs) | `store::tests` and `removal_lifecycle` |
| Storage migration and recovery | [migration.rs](src/migration.rs), [store.rs](src/store.rs) | `migration::tests` and `removal_lifecycle` |
| Settings, startup, Everything IPC | [panel.rs](src/panel.rs), [startup.rs](src/startup.rs), [search.rs](src/search.rs) | Isolated registry and IPC tests, optional client checks |
| App icon, package, notices | [build.rs](build.rs), [package.ps1](tools/package.ps1), [notices.py](tools/notices.py) | [Distribution checklist](docs/DISTRIBUTION.md) |

## Boundaries

- Keep the app native to Windows using Rust, GPUI, GPUI Kit and windows-rs. Verify APIs against [Cargo.lock](Cargo.lock) and the resolved crate source. The active Kit backend is `gpui-pre`. Prefer existing components.
- Keep ordinary desktop work independent of Everything. Never add a full-disk index, web runtime, telemetry or permanent polling loop.
- Mapping and removing a fence change the layout only. Never silently overwrite a destination, remove unverified originals, or fall back to a different storage root when a drive goes offline.
- Treat native callbacks as reentrant. Send events to GPUI. Keep Shell operations that may pump messages off the UI thread. Retain bounded caches, cancellation and stale-result checks.
- Use disposable fixtures. `DESKNEST_HOME` redirects profile files only. It cannot isolate the production mutex, registry, Shell, or external paths. Never test with personal files or change a user's startup entry.
- Keep `target/`, `dist/`, machine paths, credentials, crash logs and test profiles out of commits. Research copies under build output are local only. Do not incorporate reference project code without a license review.

## Before handing off

Run these from the repository root on Windows with the MSVC toolchain.

~~~powershell
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
~~~

Use [TESTING.md](TESTING.md) for the affected desktop scenarios. Report what ran, what was simulated and what remains untested. Record durable decisions or changed contracts once, in the owning document. Avoid repeating source code in prose.
