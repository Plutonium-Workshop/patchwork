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
cargo test             # 174 unit tests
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

Both paths produce the same application. Either toolchain can build the distributable installer; the v0.1.0–v0.1.3 installers were built with the GNU toolchain on this machine.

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
| `assets/wordmark-light.png`, `assets/wordmark-dark.png` | Transparent 1407×255 horizontal wordmarks cropped from `assets/brandmark/pwblack.png` by `examples/mkicon.rs`; the light art is for dark backgrounds and the dark art is for light backgrounds on the sign-in screen |
| `scripts/make-icon.ps1` | Runs `cargo run --quiet --example mkicon` to regenerate the logo, icon and wordmark assets from the brandmark PNGs (no external PowerShell modules needed) |
| `installer/patchwork.iss` | Inno Setup 6 script: installs `patchwork.exe`, Start Menu and optional desktop shortcuts with the AppUserModelID `Patchwork.Patchwork.Desktop`, registers the `patchwork://` protocol under `HKCU`, and uninstalls cleanly |
| `scripts/package.ps1` | Builds the release binary and, when Inno Setup is installed (`ISCC.exe` on `PATH` or in `%LOCALAPPDATA%\Programs\Inno Setup 6` / `C:\Program Files (x86)\Inno Setup 6`), compiles the installer into `dist\` |
| `scripts/release.ps1` | One-command release after you commit on `main`: bumps the version, runs tests and `scripts/package.ps1`, commits and tags `Release vX.Y.Z`, pushes `main` and the tag, and publishes a GitHub release with generated notes and the installer asset (see Automated release) |

Typical release build:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\make-icon.ps1   # only when the brandmark changes
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\package.ps1
```

`scripts\package.ps1 -SkipBuild` compiles the installer from the existing `target\release\patchwork.exe`; `-NoInstaller` stops after the release build. If Inno Setup is not installed, the script prints instructions and leaves the release binary in `target\release\`.

For the 0.1.0 installer, Inno Setup 6.7.3 was installed per-user (`%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`) and `scripts\package.ps1 -SkipBuild` compiled the script to `dist\Patchwork-Setup-0.1.0.exe`. That build was test-installed silently per-user into a temp folder (`/VERYSILENT /CURRENTUSER /NOICONS /DIR=...`): the installed app started and the uninstaller removed the files and registry keys. The interactive wizard and the Start Menu/desktop shortcuts were not clicked through.

## Automated release

`scripts\release.ps1` turns new commits into a new version, a new installer and a GitHub release with a generated change summary. Commit your changes on `main` first, then run it from the repository root:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release.ps1 -DryRun   # preview only
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release.ps1           # build, push and publish
```

What the script does:

1. **Preflight.** Requires a clean working tree on `main` (for a real run), fetches `origin main` and stops if local `main` is behind it. Reads `owner` and `repo` from the `origin` remote URL, which must be a GitHub URL.
2. **Version.** Finds the newest `vX.Y.Z` tag reachable from `HEAD` and requires at least one new commit since that tag. The next version is a patch bump by default (`-Bump minor` or `-Bump major` changes that); if `Cargo.toml` already holds a version higher than the latest tag, that version is used instead. `-Version X.Y.Z` sets an exact version, which must be higher than the latest tag. Without any tags the `Cargo.toml` version is used. When the chosen version already equals the `Cargo.toml` version (a pre-bumped version ahead of the latest tag, a repository without tags, or a matching `-Version`), no version commit is made and the tag is placed on the current `HEAD`.
3. **Build.** If the version changes, writes it to `Cargo.toml` and to the `patchwork` entry in `Cargo.lock`; then runs `cargo test --lib` (unless `-SkipTests`) and `scripts\package.ps1`, and checks that `dist\Patchwork-Setup-X.Y.Z.exe` exists. If tests or the build fail, both Cargo files are restored (when they were changed) and nothing is committed.
4. **Commit, tag, push.** If the version changed, commits only `Cargo.toml` and `Cargo.lock` as `Release vX.Y.Z`; creates the tag `vX.Y.Z` at that release commit (or at the current `HEAD` when no version commit was needed); then pushes `main` and the tag to `origin`.
5. **GitHub release.** Creates the release as a draft, uploads the installer, then publishes the release as the latest one (running again, or with `-Resume`, updates the existing release or draft for the tag and replaces an asset with the same name). The notes are built from commit subjects since the previous tag: `feat:`/`feature:` prefixes go under **Features**, `fix:`/`bugfix:` under **Fixes**, and all other subjects under **Other changes**, each with a 7-character commit link, followed by a compare link to the previous tag. An **Installer** section lists the asset name, SHA-256 and size. The installer is uploaded as `Patchwork-Setup-X.Y.Z.exe` and the release URL is printed. A copy of the notes is written to `dist\Release-Notes-vX.Y.Z.md`.

| Option | Effect |
|---|---|
| `-DryRun` | Shows the next version, tag, installer name and release notes, then exits. Changes no files, builds nothing, and makes no push or GitHub API call. Works even with uncommitted changes (it prints a note). |
| `-Version X.Y.Z` | Release this exact version. |
| `-Bump patch\|minor\|major` | Which part to bump when `-Version` is not given (default `patch`). |
| `-SkipTests` | Skip `cargo test --lib` before building the installer. |
| `-Resume` | Continue after a failed push or upload when the tag `vX.Y.Z` already exists at `HEAD` (with or without a version commit): rebuilds the installer, pushes again (safe if already pushed), and creates or updates the release. An existing asset with the same name is deleted and uploaded again. |

Requirements: the same tools as `scripts\package.ps1` (Rust toolchain, C compiler, Inno Setup 6), push access to `origin` (Git Credential Manager or another configured Git credential helper), and a GitHub token that can publish releases in the repository. The token is read from `GITHUB_TOKEN`, then `GH_TOKEN`, and otherwise from the Git credential helper for `https://github.com`; the helper lookup is non-interactive and the token is never printed. Commit messages with `feat:` or `fix:` prefixes give grouped notes, but any subject is listed.

The local commit and tag are created before the pushes, and the GitHub release is created only after both pushes succeed. If a push or upload fails, the script stops with the command to continue with `-Resume`. The asset name `Patchwork-Setup-X.Y.Z.exe` matches what the app's updater and the landing page Download button look for. The release stays a draft until the installer asset has been uploaded, so a failed upload does not leave a public release without its installer.

Verification status: the script passed a syntax check and 189 assertions in Windows PowerShell 5.1 (78 helper, 77 end-to-end and 34 version edge-case assertions), using temporary Git repositories with a local bare `origin` and a local mock of the GitHub REST API (draft-first publish, asset upload and replacement, existing draft reuse, `-Resume`, dry-run variants, build-failure restore, and no-tag / pre-bumped / matching `-Version` releases without a version commit). `-DryRun` on this repository previewed v0.1.1 and v0.1.2. On 2027-01-01 the script ran live against this repository with `-Version 0.1.2`: it ran the 62 unit tests, built `dist\Patchwork-Setup-0.1.2.exe` (10,655,778 bytes, SHA-256 `73abf4844fcff995fa637ff48ac5ae08abcfed164ce230c8bb1f2dd405f5649a`), committed `Release v0.1.2` (`f9341c7`), pushed `main` and tag `v0.1.2`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.2 with the installer asset. On the same day it ran live with `-Version 0.1.3`: it ran all 70 unit tests, built `dist\Patchwork-Setup-0.1.3.exe` (10,801,784 bytes, SHA-256 `6a7f71037b27d78336ac94c425d07536236b83703cdc0f9039fd337f6e993049`), committed `Release v0.1.3` (`6cc7f03`), pushed `main` and tag `v0.1.3`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.3 with the installer asset; the release notes were replaced with a curated bug-fix summary. Later on the same day it ran live with `-Version 0.1.4`: all 72 unit tests passed, built `dist\Patchwork-Setup-0.1.4.exe` (10,815,567 bytes, SHA-256 `b0bb01a51bebf161c8da31319f081b061cbdc560e434d915a49a71fb7e69adce`), committed `Release v0.1.4` (`093981d`), pushed `main` and tag `v0.1.4`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.4 with the installer asset; the release notes were replaced with a curated bug-fix summary. Because a real run requires a clean tree, commit `scripts\release.ps1` before using it. On 2027-01-01 it ran live with `-Version 0.1.5`: all 131 unit tests passed, it built `dist\Patchwork-Setup-0.1.5.exe` (11,203,253 bytes, SHA-256 `74aac5ef294b15fe7fccabb23e7de7b07bd18020ddcefa37c60ee1b99b628f6a`), committed `Release v0.1.5` (`a1f19ec`), pushed `main` and tag `v0.1.5`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.5 with the installer asset. On the same day it ran live with `-Version 0.1.6`: all 131 unit tests passed, it built `dist\Patchwork-Setup-0.1.6.exe` (11,327,783 bytes, SHA-256 `b29b62df6a43604f98a459752f8dd9766fb1a730e202f7fe72c7cf7c597f0275`), committed `Release v0.1.6` (`9fce817`), pushed `main` and tag `v0.1.6`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.6 with the installer asset. On the same day it ran live with `-Version 0.1.7`: all 131 unit tests passed, it built `dist\Patchwork-Setup-0.1.7.exe` (11,315,508 bytes, SHA-256 `af5b58af91892c55fed29d9eee5ef3291c63c493cd3190cb8637c9f74d446b8e`), committed `Release v0.1.7` (`47a51e9`), pushed `main` and tag `v0.1.7`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.7 with the installer asset. On 2027-01-01 it also ran live with `-Version 1.0.0`: all 132 unit tests passed, it built `dist\Patchwork-Setup-1.0.0.exe` (11,331,500 bytes, SHA-256 `0bfe467cdb90d2336d4dc35c3a0ab63cfc9ec2bad1379eb7f27d989120a68060`), tagged the current commit `ed75fba` as `v1.0.0` (Cargo.toml already contained 1.0.0, so no version commit was made), pushed `main` and tag `v1.0.0`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.0.0 with the installer asset; the release title and notes were replaced with a curated summary. On 2027-01-02 it ran live with `-Version 1.1.0`: all 139 unit tests passed, it built `dist\Patchwork-Setup-1.1.0.exe` (11,349,602 bytes, SHA-256 `c6e27f3f04b7c23a8726169109367acc289d477acb9ddc0292b226c2ebea9768`), committed `Release v1.1.0` (`9efd729`), pushed `main` and tag `v1.1.0`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.1.0 with the installer asset; the release title and notes were replaced with a curated summary. On 2027-01-02 it ran live with `-Version 1.2.0`: all 143 unit tests passed, it built `dist\Patchwork-Setup-1.2.0.exe` (11,316,760 bytes, SHA-256 `0416e7a7e7c103ff89a2d042e8623faefa4c3e8de5d791d04ee2aac1ee811e5e`), committed `Release v1.2.0` (`9b9f7ff`), pushed `main` and tag `v1.2.0`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.2.0 with the installer asset; the release title and notes were replaced with a curated summary. On 2027-01-02 it ran live with `-Version 1.3.0`: all 171 unit tests passed, it built `dist\Patchwork-Setup-1.3.0.exe` (11,454,174 bytes, SHA-256 `d3940d5753d730c1a1f0520c1bd1e0fb894756710f9b62384aff03acc7fbe552`), committed `Release v1.3.0` (`e04237a`), pushed `main` and tag `v1.3.0`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.3.0 with the installer asset; the release title and notes were replaced with a curated summary. On 2027-01-02 it ran live with `-Version 1.4.0`: all 174 unit tests passed, it built `dist\Patchwork-Setup-1.4.0.exe` (11,444,709 bytes, SHA-256 `38cd4b75c1f0291e6ea8de2e7e283236fc70c15a110fcfb49c2e4f45cfd1c115`), committed `Release v1.4.0` (`b3e0f34`), pushed `main` and tag `v1.4.0`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.4.0 with the installer asset; the release title and notes were replaced with a curated summary. On 2027-01-02 it ran live with `-Version 1.4.1`: all 180 unit tests passed, it built `dist\Patchwork-Setup-1.4.1.exe` (11,442,954 bytes, SHA-256 `a6b669075a26255d42d5bca48ae4821be2e68a1c6a21eacec3615eb799876bb1`), committed `Release v1.4.1` (`a7d96a9`), pushed `main` and tag `v1.4.1`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.4.1 with the installer asset; the release title and notes were replaced with a curated summary. After the chain push fixes it ran again with `-Version 1.4.1 -Resume` from commit `925f779`: all 183 unit tests passed, it rebuilt `dist\Patchwork-Setup-1.4.1.exe` (11,423,599 bytes, SHA-256 `fa2792e1f5035a05edf8af29b74ba767138bb986f46268f75c74ff0eb8668987`), moved tag `v1.4.1` to `925f779`, pushed `main` and the tag, and replaced the installer asset and curated notes on the release. On 2027-01-02 it ran live with `-Version 1.4.2`: all 190 unit tests passed, it built `dist\Patchwork-Setup-1.4.2.exe` (11,440,900 bytes, SHA-256 `c6919ca7d88ec97d9e893b80709d5044d0e9cd09aa7796be1057725578c5f99e`), committed `Release v1.4.2` (`505bcdd`), pushed `main` and tag `v1.4.2`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.4.2 with the installer asset; the release title and notes were replaced with a curated summary.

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
