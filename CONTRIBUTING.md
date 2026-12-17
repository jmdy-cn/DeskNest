# Contributing to DeskNest

Start with a concrete desktop workflow. A useful issue describes what the user did, where their files were before and after, and what they expected. For a new feature or a new dependency, explain the benefit and the cost to an idle desktop before investing in a large implementation.

Use the [task map](AGENTS.md#find-the-change) to find the code and the [architecture notes](ARCHITECTURE.md) to understand the invariants.

## Set up Windows

1. Install Git, Visual Studio Build Tools with **Desktop development with C++**, and a Windows SDK with the resource compiler (`rc.exe`).
2. Install [Rust via rustup](https://rustup.rs/). Use the `x86_64-pc-windows-msvc` host. The 0.1.5 preview was tested with Rust 1.100.0. The minimum supported Rust version has yet to be established.
3. Fork the repository, clone your fork and open PowerShell in its root. Use PowerShell 7 and Python 3 for packaging. Everything is optional.

~~~powershell
rustup toolchain install stable-x86_64-pc-windows-msvc --component rustfmt,clippy
rustup override set stable-x86_64-pc-windows-msvc
git switch -c fix/describe-the-problem
cargo build --locked --release
~~~

If the linker or resource compiler is missing, check the Visual Studio workloads and try Developer PowerShell for VS. Keep `Cargo.lock` under version control. Resolve dependencies deliberately when a change requires them.

## Run in isolation

Exit any existing DeskNest instance from its tray menu first. A second normal launch activates the existing instance, even with a different profile. The following example uses a fresh profile and a separate folder containing one synthetic file. It restores the environment when the process exits.

~~~powershell
$previous = $env:DESKNEST_HOME
$run = New-Item -ItemType Directory -Path (Join-Path $env:TEMP "desknest-$([guid]::NewGuid())")
try {
    $env:DESKNEST_HOME = Join-Path $run.FullName "profile"
    $sample = New-Item -ItemType Directory -Path (Join-Path $run.FullName "sample")
    Set-Content -LiteralPath (Join-Path $sample.FullName "example.txt") -Value "test"
    Write-Host "Map this folder in DeskNest" $sample.FullName
    cargo run --locked --release
} finally {
    $env:DESKNEST_HOME = $previous
}
~~~

The directory remains available for inspection. Confirm its contents before cleaning it up. Use **only** the sample folder for mapping and file operations. Running the development build still uses the desktop, current user's registry and real Shell. Leave startup disabled.

## Make a focused change

- Reproduce the issue in isolation. Add a regression where feasible. Desktop scenarios use [a separate process](src/lifecycle.rs) and a dedicated test mutex.
- Follow the existing Rust style and Chinese UI terminology. Keep work on the UI thread short. Check GPUI behavior against the resolved local sources with `cargo metadata --locked --format-version 1`.
- For persistence changes, describe old-layout compatibility, the commit point and what survives a failure. For rendering changes, compare the same fixtures at the same DPI, including both themes.
- Run the [standard checks and relevant desktop tests](TESTING.md). Review `git diff --check` and `git status --short`. Update documentation when behavior or an invariant changes.

## Send a pull request

Target `main`. Include the workflow, the reason for the fix and test results with OS version, scaling and any unverified cases. For visual changes, use screenshots of synthetic files. Never attach raw layouts, private paths, credentials or unredacted crash logs. Avoid unrelated formatting changes.

By contributing, you agree to license your intentional contributions under the project's [Apache-2.0 license](LICENSE). Include the origin and terms of any third-party code or assets. See [distribution](docs/DISTRIBUTION.md) before changing dependencies.
