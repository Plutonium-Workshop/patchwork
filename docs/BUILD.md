# Building Patchwork

## Prerequisites

| Requirement | Notes |
|---|---|
| Rust (stable, 1.80 or newer) | `rustup` toolchain; developed and tested with Rust 1.100.1 |
| Git for Windows | Must be in `PATH` as `git` (or set `PATCHWORK_GIT` to the full path of `git.exe`). Local Git features shell out to the real `git` executable |
| C compiler for bundled SQLite | `rusqlite` uses the `bundled` feature and compiles SQLite from source. On Windows install **Visual Studio Build Tools** with the "Desktop development with C++" workload |
| Windows 10 1809+ or Windows 11 | ConPTY (used by the integrated terminal) requires a modern Windows 10/11 |
| Inno Setup 6 (optional) | Only needed to compile the installer (`ISCC.exe`) |

The Windows SDK APIs used (Credential Manager via `keyring`, WinRT toast notifications, `CreateMutexW`, registry, `ShellExecute`) are linked through the Rust crates in `Cargo.toml`; no separate SDK setup is needed beyond the C++ build tools.

## Recommended toolchain (MSVC, default)

On a normal Windows machine install `rustup` with the default `stable-x86_64-pc-windows-msvc` toolchain and Visual Studio Build Tools (C++ workload). Then:

```powershell
cargo build            # debug build -> target\debug\patchwork.exe
cargo run              # build and launch
cargo test             # 52 unit tests
cargo build --release  # optimised build -> target\release\patchwork.exe
```

Release profile settings are in `Cargo.toml` (`opt-level = 3`, thin LTO, `codegen-units = 4`, symbols kept).

## Toolchain used during development (GNU + rust-lld)

The build machine for this session had no MSVC installed. It used:

- Rust 1.100.1 `stable-x86_64-pc-windows-gnu`
- `.cargo/config.toml` redirecting the linker to `rust-lld` for `x86_64-pc-windows-gnu`
- a `w64devkit` GCC toolchain on `PATH` so `cc`, `dlltool` and `ar` from the GNU binutils are available for the bundled SQLite build

Example build command (Git Bash):

```sh
export PATH="$HOME/.cargo/bin:/path/to/w64devkit/bin:$PATH"
cargo build
```

Without a GNU C toolchain on `PATH`, the GNU target fails with `error calling dlltool 'dlltool.exe': program not found`. Either add the toolchain or use the MSVC target above.

Both paths produce the same application. Distributable installers should be built with the MSVC toolchain.

## Environment variables

| Variable | Effect |
|---|---|
| `PATCHWORK_GIT` | Overrides the Git executable used by `src/git.rs` (default: `git` from `PATH`) |
| `RUST_LOG` / `RUST_BACKTRACE` | Standard Rust diagnostics; errors in the app are shown in the UI and toasts |

## Running tests

```sh
cargo test
```

The unit tests create temporary Git repositories, in-memory SQLite databases, ConPTY sessions and small helper inputs; they do not call GitHub and do not require credentials. See [TESTING.md](TESTING.md) for what each test covers.

## Packaging

Packaging assets live in `installer/` and `scripts/`:

| File | Purpose |
|---|---|
| `assets/icon.ico`, `assets/icon-256.png`, `assets/logo-mark.png` | Patch mark icons generated from `assets/brandmark/pwblacklogo.png` by `examples/mkicon.rs` |
| `scripts/make-icon.ps1` | Runs `cargo run --quiet --example mkicon` to regenerate `assets/logo-mark.png`, `assets/icon-256.png` and `assets/icon.ico` from the brandmark PNG (no external PowerShell modules needed) |
| `installer/patchwork.iss` | Inno Setup 6 script: installs `patchwork.exe`, Start Menu and optional desktop shortcuts with the AppUserModelID `Patchwork.Patchwork.Desktop`, registers the `patchwork://` protocol under `HKCU`, and uninstalls cleanly |
| `scripts/package.ps1` | Builds the release binary and, when Inno Setup is installed (`ISCC.exe` on `PATH` or in `%LOCALAPPDATA%\Programs\Inno Setup 6` / `C:\Program Files (x86)\Inno Setup 6`), compiles the installer into `dist\` |

Typical release build:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\make-icon.ps1   # only when the brandmark changes
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package.ps1
```

`scripts\package.ps1 -SkipBuild` compiles the installer from the existing `target\release\patchwork.exe`; `-NoInstaller` stops after the release build. If Inno Setup is not installed, the script prints instructions and leaves the release binary in `target\release\`.

For the 0.1.0 installer, Inno Setup 6.7.3 was installed per-user (`%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`) and `scripts\package.ps1 -SkipBuild` compiled the script to `dist\Patchwork-Setup-0.1.0.exe`. That build was test-installed silently per-user into a temp folder (`/VERYSILENT /CURRENTUSER /NOICONS /DIR=...`): the installed app started and the uninstaller removed the files and registry keys. The interactive wizard and the Start Menu/desktop shortcuts were not clicked through.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `error calling dlltool 'dlltool.exe': program not found` | Using the GNU target without binutils. Put a GNU toolchain (w64devkit / MSYS2 `mingw-w64-x86_64-binutils`) on `PATH`, or switch to the MSVC target |
| `linker 'link.exe' not found` | Using the MSVC target without Visual Studio Build Tools. Install the C++ workload or switch to the GNU target with `.cargo/config.toml` |
| `failed to run custom build command for rusqlite` | No C compiler found. Install the C++ build tools or add GCC to `PATH` |
| Git features report `git` not found | Install Git for Windows and make sure `git.exe` is on `PATH`, or set `PATCHWORK_GIT` |
| Terminal session does not start | ConPTY requires Windows 10 1809 or later; check the shell chosen in Settings → Terminal exists (`pwsh`, Windows PowerShell, `cmd.exe`, Git Bash are auto-detected) |
| Window opens blank or the app exits immediately | Launch from a terminal to capture stderr (`target\debug\patchwork.exe`), and check `%LOCALAPPDATA%\Patchwork\` for the database |
| Local database could not be opened | Patchwork continues with an in-memory database and shows a banner; check permissions on `%LOCALAPPDATA%\Patchwork\` |
