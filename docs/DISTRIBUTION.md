# Licensing and distribution

[DeskNest](../README.md) uses [Apache-2.0](../LICENSE) for original project code and documentation. Keep the license with source and binary distributions. Preserve applicable notices and mark modified files when redistributing a derivative. The license contains a patent grant with conditions and does not grant rights to project trademarks.

## Third-party boundaries

- The locked Windows dependency set includes GPUI, GPUI Kit and windows-rs. Each dependency keeps its own license. GPUI Kit assets include Lucide icons with separate notices.
- The unmodified [option-ext 0.2.0 source archive](https://crates.io/api/v1/crates/option-ext/0.2.0/download) is available under MPL-2.0. Keep the source link and license accessible to binary recipients. Revisit source availability if changing that dependency.
- DeskNest implements the documented [Everything IPC format](https://www.voidtools.com/support/everything/sdk/ipc/) independently. The release excludes the Everything application, SDK source, headers and DLLs. SDK permissions do not establish the right to redistribute the client.
- [DeskBox](https://github.com/Tianyu199509/DeskBox) and [PecoFence](https://github.com/DayuanJiang/PecoFence) were product and design references. No code from either project is included. Avoid copying or translating GPL-covered code into the Apache-licensed tree.

## Package a preview

Run the [checks](../TESTING.md), then use PowerShell 7 and Python 3 from the repository root.

~~~powershell
.\tools\package.ps1
~~~

The script uses [a separate release build](../tools/release_build.py) under `target/package`. It remaps the checkout, home, Cargo and Rust toolchain paths for all crates and rejects a binary containing those local prefixes. Ordinary `cargo build` output can contain absolute paths, even with debug symbols stripped. Publish only reviewed artifacts from the packaging workflow.

The script generates `dist/THIRD-PARTY.txt` and prints the SHA-256 of `dist/DeskNest-<version>-win-x64.zip`. Extract the archive into a fresh directory to verify it. Choose a disposable Windows account or [an isolated profile](../CONTRIBUTING.md#run-in-isolation) for startup checks.

### Windows installer

Use [NSIS 3.13](https://nsis.sourceforge.io/) with the zlib compressor. Pass the path to `makensis.exe` with `-MakeNSIS` if it is outside PATH. Run the following after generating the portable ZIP.

~~~powershell
.\tools\test-installer.ps1
.\tools\installer.ps1
~~~

The [test](../tools/test-installer.ps1) uses a unique per-user folder, shortcut, uninstall registration and a private key in place of the real Run key. It installs and uninstalls the test build twice. The [production script](../tools/installer.ps1) packages only the executable, license, notices and user guide from the ZIP and writes `dist/SHA256SUMS.txt` for both artifacts. Keep the [NSIS script](../tools/DeskNest.nsi) free of recursive deletes. The profile and program directories must remain separate.

### Preflight

Before distributing a binary, review these points.

1. Confirm the version and lockfile. Check added or changed crates, bundled artwork and build inputs. [The notices generator](../tools/notices.py) uses Windows Cargo metadata, which includes build dependencies and can include optional packages. Its inventory is a review aid.
2. Review package-specific fallbacks. Taffy's MIT notice is [kept in the repository](../notices/taffy.txt). Rust i18n helper crates use the parent distribution's license. SeaHash attribution uses its manifest authors. For crates offering Apache-2.0 without a bundled license file, the standard text comes from the project license.
3. Verify that the portable archive includes `DeskNest.exe`, `LICENSE`, `THIRD-PARTY.txt` and the linked user documentation. Exclude local layouts, logs, fixtures, research material and personal paths. Check embedded paths in binaries separately before public distribution.
4. State which tests ran, identify preview limitations and report the archive hash. The packaging script does not sign, upload or install anything.
