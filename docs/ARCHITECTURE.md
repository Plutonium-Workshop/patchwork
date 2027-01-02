# Patchwork Architecture

Patchwork is a single Rust binary. A library crate (`src/lib.rs`) contains all application code and a thin binary crate (`src/main.rs`) performs Windows start-up and launches the Iced runtime.

## 1. Module map

```
src/
├── main.rs              Entry point: AUMID, protocol registration, single-instance check, iced run
├── lib.rs               Library root (module list)
├── app.rs               App struct, start-up/restore, navigation, subscriptions, run()
├── anim.rs              Short eased motion: overlay visibility, closing snapshots, route fade timing
├── message.rs           Root Message enum (all screens, overlays, window and keyboard events)
├── state.rs             All per-screen UI state, per-screen *Msg enums, Modal forms, PendingAction
├── config.rs            Settings struct, ThemeChoice, AccentChoice, PullStrategy, MergeMethod, shortcuts
├── theme.rs             Material 3-inspired colour tokens derived from the brandmark; tonal light/dark palettes; ANSI colours
├── icons.rs             Stroke SVG icon set plus embedded Font Awesome Free 6.7.2 Solid SVGs (fa-* names), cached handles
├── util.rs              Paths, time/number formatting, fuzzy matching, opening URLs/paths/Explorer
├── auth/mod.rs          OAuth Device Flow, built-in client ID and resolution, token validation, Windows Credential Manager, Secret wrapper
├── cloudflare/          Official Cloudflare API client, serde types, errors + permission guidance,
│                        DNS import/export helpers (dns_io.rs: BIND/CSV/JSON parse, BIND export),
│                        Windows Credential Manager helpers for API tokens (service Patchwork.Cloudflare)
├── composer.rs          Multi-line Markdown composer state: preview toggle, height limits, attachment Markdown
├── review.rs            PR diff patch parsing, line/range anchors, suggestion blocks, pending review payloads
├── clone.rs             Background `git clone` with progress parsing, sanitized URLs, cancellation,
│                        partial-folder cleanup and broadcast CloneEvent stream
├── git_history.rs       Safe Git invocation logging: redaction/truncation and `git_command_history` records
├── templates.rs         Built-in local project templates, license texts, validation and file scaffolding
├── db.rs                SQLite (rusqlite bundled): schema, settings, accounts, cache, workspaces, recents, alerts,
│                        local repos, git_command_history, cloudflare_credentials (metadata only), local_templates
├── git.rs               Local Git wrapper over the real `git` CLI: parsing and all local operations (branches with
│                        ahead/behind, upstream tracking, remote-tracking delete, stash pop sync, log search);
│                        runs `git` hidden (`CREATE_NO_WINDOW`, non-interactive env), output captured in-app
├── github/
│   ├── mod.rs           HTTP client, auth headers, ETag cache, rate-limit tracking, pagination, ApiError
│   ├── types.rs         Serde models for GitHub REST/GraphQL payloads (repos, issues, pulls, runs, …)
│   ├── rest_repos.rs    Repositories, contents, commits, compare, branches, tags, collaborators, events, users
│   ├── rest_issues.rs   Issues, comments, labels, milestones, timeline, reactions
│   ├── rest_pulls.rs    Pull requests, files, commits, reviews, review comments, merge, update branch
│   ├── rest_actions.rs  Workflows, runs, jobs, logs, cancel, rerun, enable/disable, dispatch, dispatch input parsing, artifacts
│   ├── rest_misc.rs     Releases, notifications, search, gists, webhooks, deploy keys, secrets, variables,
│   │                    organizations, packages, codespaces
│   ├── graphql.rs       Pinned repos, contribution calendar, Projects v2 (read + add item/update field), review threads + resolve, draft toggle
│   └── sealed_box.rs    libsodium sealed box (crypto_box + blake2) for Actions secrets
├── md_images.rs         On-demand Markdown image and SVG badge downloader: global URL cache, public HTTP(S) fetch (8 MB cap, 20 s timeout), raster/SVG decode, broadcast completion events
├── terminal.rs          ConPTY sessions (portable-pty), VT100 parser (vt100), query replies, TerminalManager
├── syntax.rs            syntect highlighting (fancy-regex) for viewer, diffs and editor preview
├── windows.rs           Windows API integration: AUMID (with DisplayName/IconResource), toasts, mutex, inbox, protocol, editors, URLs, theme, runtime taskbar/window icons (WM_SETICON large + small from embedded ICO)
├── message.rs           (see above)
├── update/              Update logic (the Elm "update" half)
│   ├── mod.rs           Tick scheduler, shortcuts, palette, command dispatch, window events, run_blocking
│   ├── auth.rs          Sign-in/out, device polling, account switching, scope refresh
│   ├── github_a.rs      Repositories, remote repo, issue overlay, pull overlay
│   ├── github_b.rs      Global issues/pulls (incl. closed/merged/draft filters), Actions, notifications, search, social, activity, updater
│   ├── local.rs         Local Git, History (search/filters), Compare, Workspace, Git command history state updates
│   ├── editor.rs        Terminal sessions UI events, integrated editor
│   ├── cloudflare.rs    Cloudflare connect/switch/disconnect, zones/DNS, Workers, Pages, Tunnels, analytics
│   ├── templates.rs     GitHub template search/generate, local template create/edit/delete
│   └── misc.rs          Modals (clone progress, release notes generation), confirmations, pending actions, Settings, updater install
└── ui/                  View layer (the Elm "view" half)
    ├── style.rs         Material 3-inspired widget styles and shape scale (buttons, inputs, cards, dialogs, badges, scrollbars, title/status bar)
    ├── common.rs        Building blocks: page/card/section, text tokens, inputs, search bar, textarea, tabs, states,
    │                    markdown subset renderer, diff viewer, modal frame, avatar
    ├── shell.rs         Window composition: top app bar, 12-destination navigation drawer, hub tab strips, status bar, toasts, screen dispatch, overlays, brand-kit marks
    ├── tutorial.rs      Six-step first-run/guest welcome tour overlay and step content
    ├── markdown.rs      Markdown renderer (inline spans, code blocks, tables, lists, quotes, downloaded images and SVG badges, link chips for failed loads)
    ├── ports.rs         Ports & tunnels screen (listeners, quick commands, cloudflared tunnels)
    ├── login.rs, dashboard.rs, repos.rs, remote.rs, issues.rs, pulls.rs, actions.rs, notifications.rs,
    ├── search.rs, social.rs, activity.rs, local.rs, history.rs, compare.rs, workspace.rs, terminal.rs,
    ├── branches.rs      Branch manager: current summary, relationship view, local/remote lists, tracking, compare
    ├── stashes.rs       Stash manager: create with message/untracked, list, inline diff, apply/pop/drop, conflicts
    ├── git_history.rs   Git command history: search, status filters, detail output
    ├── templates.rs     Repository templates screen: GitHub templates + local/custom project templates
    ├── cloudflare.rs    Cloudflare manager tabs: Overview, Domains & DNS, Workers, Pages, Tunnels, Analytics, Accounts
    └── editor.rs, settings.rs, modals.rs, palette.rs
```

## 2. Runtime and concurrency model

- **Iced 0.13** drives the event loop and rendering (GPU via `iced_wgpu`). The app uses the Elm architecture: `App::update(&mut self, Message) -> Task<Message>` and `shell::view(&App) -> Element<Message>`.
- **Message-driven state**: every user action, timer tick, terminal output event, window event and keyboard event is a `Message`. Handlers live in `src/update/*.rs`, one module per domain, and return `Task<Message>` for asynchronous follow-up work.
- **Tokio** (enabled through Iced's `tokio` feature) runs async tasks created with `Task::perform`. Network calls use `reqwest` with `native-tls` (Windows SChannel).
- **Blocking work** (Git subprocesses, file dialogs, filesystem, PTY spawn, installer launch) runs through `update::run_blocking`, which wraps `tokio::task::spawn_blocking`. UI state is never touched from worker threads; results come back as messages. `update::local::git_task` is the shared helper for "run this closure against a `Git` instance and map the result to a message".
- **PTY output** is delivered through a global `tokio::sync::broadcast` channel (`terminal::term_events()`); an Iced subscription (`terminal_stream`) forwards `TermEvent::Output` / `Exited` into `Message::TermEvent`.
- **Clone progress** uses the same broadcast pattern: `clone::start(url, destination)` spawns the async `git clone` with progress output, emits `CloneEvent::{Started, Progress, Done, Cancelled}` on `clone::events()`, and the `clone_event_stream` Iced subscription turns those into `Message::CloneEvent`. `clone::cancel()` sets the active cancellation token and kills the git process; partial destination folders created for the cancelled clone are removed. Closing the window also calls `clone::cancel()`.
- **Cloudflare credentials** live only in Windows Credential Manager (`Patchwork.Cloudflare`, one target per saved connection). SQLite stores account metadata, labels, active selection and status only. API tokens are never logged, shown after entry or included in command history; the client sends them only in the `Authorization: Bearer` header to `api.cloudflare.com`.
- **Markdown images** use the same pattern: `md_images::request(url)` starts a one-time download on a dedicated Tokio runtime (public URLs only, no GitHub token), caches the decoded raster or SVG handle, and sends the URL on `md_images::events()`; the `markdown_image_stream` subscription turns that into `Message::MarkdownImageLoaded`, which redraws the view. GitHub `blob` image URLs are converted to `raw.githubusercontent.com` first.
- **Tick scheduler**: one 200 ms `Subscription` (`Message::Tick`) drives toast expiry, periodic resizes for terminal sessions, system-theme polling, deep-link inbox polling, token expiry checks, OAuth device-flow polling, notification polling (default 60 s, minimum 30 s), auto-fetch (default 10 min, 0 disables), workflow-run refresh while a run detail is open and the background update check (once after startup, then every 24 hours by default).
- **Animation frames**: a 30 fps `Subscription` (`Message::AnimTick`) is added only while something is moving (`App::subscription` asks `AnimState::active`, plus the ports output reveal and toast enter). It renders the modal/palette open and close transitions (dimmed backdrop fades, panel eases a few pixels), the short route-change fade, the toast rise and the expanded output-panel fade, and prunes finished closing snapshots. When nothing moves the subscription is removed, so the app stays idle.

## 3. State and navigation

- `App` (`src/app.rs`) owns settings, database handle, account list and active token, a `GitHub` client, navigation (`Route`, `route_history`), overlays (`issue_view`, `pull_view`, `Modal`), palette, toasts, a recently visited repository list (`recent_repos`), live chain push progress (`chain_push`), the detected VS Code executable (`vscode`) and one state struct per screen (`ReposState`, `RemoteRepoState`, …).
- `Route` covers Dashboard, Activity, Notifications, Search, Repositories, RemoteRepo{owner,name}, Templates, Issues, Pulls, Actions, Gists, Organizations, Profile{login}, Local, Branches, Stashes, History, GitHistory, Compare, Cloudflare, Workspace, Terminal, Editor, Settings. Routes serialise to a string so the last route can be restored on start-up (`restore_route`).
- Async data is wrapped in `Load<T>` (`Idle | Loading | Ready(T) | Failed(String)`), which every screen renders uniformly (loading row, error block, empty state, or content).
- Overlays are composed in `ui::shell::view` with Iced's `stack`: base screen → palette → modal → welcome tour → toasts. Issue detail and PR detail are full-window panels dispatched by `issues::overlay` / `pulls::overlay`; the remote file viewer/commit detail is stacked over the repository screen by `remote::overlay`.
- Every account change calls `reset_account_scoped_state()` so data from one account never leaks into another session.

## 4. GitHub client (`src/github/`)

- **Construction**: `GitHub::new(token_option, cache_db)` builds a `reqwest::Client` with GitHub's required headers (`User-Agent: Patchwork`, `Accept: application/vnd.github+json`, `X-GitHub-Api-Version: 2022-11-28`, bearer token when signed in). `App::reset_github()` rebuilds it on sign-in, switch or sign-out.
- **REST helpers**: `get_json`, `get_json_accept`, `get_bytes`, `send_json`, `send_empty`, `post_multipart`, plus raw response handling for job logs and download redirects.
- **Caching**: GET JSON requests consult the `http_cache` SQLite table; `ETag` is sent as `If-None-Match` and `304 Not Modified` responses are served from cache. Raw bytes and logs bypass the cache.
- **Rate limits**: response headers `x-ratelimit-remaining`, `x-ratelimit-limit`, `x-ratelimit-reset`, `x-ratelimit-resource` update a process-wide `RateInfo` shown in the status bar. A `401` sets `AUTH_EXPIRED`, which drives the session-expired banner. There is no automatic retry/backoff queue.
- **Pagination**: `Page<T> { items, next_page }`; `next_page_from_link` parses the `Link` header's `rel="next"` page number. Screens keep page state and append with "Load more". GraphQL calls use the documented `after` cursors where applicable.
- **Errors**: non-success responses map to `ApiError` with status, message and GitHub's documentation URL; `ApiError::user_message()` turns common statuses (401/403/404/422/429/5xx) and rate-limit hints into actionable text shown in error blocks and toasts.
- **GraphQL**: `graphql.rs` posts to `POST /graphql` for pinned repositories, the contribution calendar, Projects v2 items, review threads and thread resolution, PR draft toggling (GraphQL mutation) and the GraphQL rate limit. REST data and GraphQL data are merged in `state.rs` types where needed. GraphQL response structs use `#[serde(rename_all = "camelCase")]` so fields such as `nameWithOwner` and `totalContributions` deserialize; profile pinned/contribution failures are stored as `Result` values and shown as error boxes instead of zeros.
- **Custom media types**: `apply_auth_with_accept` adds exactly one `Accept` header. `get_bytes` (raw files, logs, release assets) and `get_json_accept` (text-match search) use it so a custom `Accept` replaces the default `application/vnd.github+json` instead of appending a second header. Appending caused GitHub's release-asset endpoint to return JSON metadata instead of the installer `.exe`.
- **Sealed box**: `sealed_box::seal(public_key_b64, plaintext)` implements X25519 + XSalsa20-Poly1305 + BLAKE2b (`crypto_box`, `blake2`) so Actions secrets are encrypted with the repository public key before `PUT .../actions/secrets/{name}`. Plaintext is never logged or stored.

## 5. Local Git (`src/git.rs`)

- `git::repos_in_folder(root)` returns the root itself and direct child folders that contain a `.git` entry (normal clones, worktrees and submodules), sorted by path. The app registers those paths with `db.local_register` (`INSERT OR IGNORE`, `last_opened = 0`) on startup and when the Local list loads.
- `Git::new(root)` stores the repository root; every command runs `git -C <root> <args>` (via `PATCHWORK_GIT` or `git` from `PATH`) with a clean non-interactive environment (`GIT_TERMINAL_PROMPT=0`, `GIT_EDITOR=true`, `LC_ALL=C`). `Git::config_set` places `-C <root>` before the `config` subcommand.
- **Parsers** (pure functions, unit-tested): porcelain v2 status (`git status --porcelain=v2 --branch -z --untracked-files=all`) handles renamed, conflicted, untracked and path-with-spaces records; NUL/record-separated `git log` output with parents/refs; unified diff into `FileDiff`/hunks; `git blame --line-porcelain`; ahead/behind counts.
- **Operations**: status, staging, discard, commit/amend, diff variants, branches (create/switch/rename/delete/publish/merge), conflict detection and resolution, start/continue/abort for merge, rebase, cherry-pick and revert (accepting identity overrides for their commits), Undo last commit (`reset --soft HEAD~1`), fetch, pull strategies, push, force-with-lease, tags, stashes, remotes (add/edit/remove), identity, log/graph, compare, blame, show/file history, safe path joins for writing worktree files.
- **Chain push for giant commits**: `push`, `push_branch` and `publish_branch` first call `try_chain_push` (skipped for `--force-with-lease` and tag pushes). It reads the remote branch tip with `git ls-remote --heads origin`, lists unpushed commits with `git rev-list --reverse --topo-order`, and reads each non-merge commit's changes with `git diff-tree -r --raw --no-renames -z` plus new blob sizes from `git cat-file --batch-check`. A commit with at least `CHAIN_PUSH_FILE_THRESHOLD` (500) changed files or more than `CHAIN_PUSH_BURST_BYTES` (100 MiB) of new content is giant. The unpushed commits must form a straight line on top of the remote branch tip: if the range contains a merge commit or is not linear, `try_chain_push` returns None and the normal push runs. `plan_chain_bursts` groups its changes into bursts of at most 100 MiB (a single larger file gets its own burst). `chain_push_commit` rebuilds the commit's tree in a temporary index (`git read-tree`, `git update-index -z --index-info`, `git write-tree`, `git commit-tree`) on top of the parent commit (or an empty-tree base commit for a root commit), checks the final tree equals the commit's tree, pushes each partial commit to a temporary `patchwork-chain-<sha>-<uuid>` branch with `--no-verify`, pushes the original commit to the real branch (small because the files already exist on the remote), and deletes the temporary branch. Normal commits before and after a giant commit are pushed in order. Non-linear histories, force pushes and tag pushes keep the normal `git push` path. `Git::run_stdin_env` writes stdin on a separate thread while the child runs, so size lookups such as `git cat-file --batch-check` cannot deadlock when their output fills a pipe. `push_with_progress`, `push_branch_with_progress` and `publish_branch_with_progress` accept a `ChainPushListener`; the app passes `chain_push_broadcast_listener(push_id)`, which stamps the push's id and sends `ChainPushProgress` snapshots (stage, burst, totals, completed work units and push id) over a broadcast channel. `chain_push_stream` turns them into `Message::ChainPushProgress`; only snapshots whose id matches `App::chain_push_id` are accepted, and `App::chain_push` drives the progress bar that `ui::shell` shows under the header. `begin_chain_push` starts a push scope, the Push/Publish/Push-branch handlers refuse to start while another local operation runs (and the branch buttons are disabled), and `end_chain_push` (on `SyncDone`/`OpDone`) clears the bar and the active id so late snapshots from an older push are ignored. A preliminary `Planning` snapshot is sent as soon as a commit with 500 or more changed files is seen, before its blob sizes are read. The bar covers planning (0–5%), building and uploading each burst (90% together, weighted by global work units so the value never moves backwards across bursts or several giant commits), finalizing and done.
- **Changes list paging**: `LocalState` keeps `staged_limit`, `unstaged_limit` and `conflict_limit` (start at `CHANGES_PAGE_SIZE` = 10; reset when another repository opens). `ui::local::change_window` returns the shown and hidden counts, and `LoadMoreStaged`, `LoadMoreUnstaged` and `LoadMoreConflicts` add 10 each.
- Dangerous operations (discard, delete branch, force push, delete repo, transfer, destructive remote actions) go through `Modal::Confirm` / `PendingAction`, executed by `update::misc::execute_pending`.

## 6. Local database (`src/db.rs`)

SQLite file at `%LOCALAPPDATA%\Patchwork\patchwork.db` (`util::db_path()`), opened with `rusqlite` (bundled SQLite 3.44). The connection is guarded by a `Mutex`; all methods return `Result<_, String>`. On failure the app falls back to an in-memory database and shows a banner. Schema (`PRAGMA user_version = 1`):

| Table | Purpose |
|---|---|
| `accounts` | GitHub accounts: login (unique), name, avatar URL, scopes, `token_ref` (Credential Manager target), added_at. **No token stored.** |
| `settings` | Key/value store; `settings` holds the serialised `Settings` JSON. |
| `http_cache` | ETag cache: URL, etag, body, fetched_at. |
| `recent_repos` | Recently visited repositories with metadata and `visited_at`. |
| `workspaces` | Workspace name, created_at, last_opened_at. |
| `workspace_repos` | Repositories (path, name) per workspace. |
| `workspace_settings` | Per-workspace key/value overrides (shell, editor). |
| `local_repos` | Known local repositories: path, name, last_opened, pinned. Detected repositories are inserted with `local_register` (`INSERT OR IGNORE`, `last_opened = 0`) so they stay after last-opened repositories without changing the order of known ones. |
| `alerts` | Local alert records: account, title, body, url, created_at, read. |

## 7. Authentication flow

1. `login` screen starts with **Sign in with GitHub** (Device Flow). The client ID comes from a saved Settings override, then the built-in Patchwork OAuth App (`BUILTIN_CLIENT_ID` or `PATCHWORK_GITHUB_CLIENT_ID`), then a value typed on the login screen. When GitHub returns a device code, Patchwork copies the user code to the clipboard and opens the verification page in the browser. A personal access token is the fallback behind **Use a personal access token instead**. A typed client ID is saved to Settings only after GitHub accepts the device-code request.
2. Token validation calls `GET /user` and reads `X-OAuth-Scopes`.
3. `auth::store_token("account-<user id>", token)` writes to Windows Credential Manager (service `Patchwork.GitHub`). `auth::Secret` wraps token strings so `Debug` prints `[redacted]`.
4. Account metadata goes to the `accounts` table; `settings.active_account` points at the active row.
5. On start-up the active account's token is loaded from Credential Manager and `App::reset_github()` creates the client. Missing credentials show a banner and require sign-in.
6. Switching account rebuilds the client, clears account-scoped state and reloads the current route. Sign-out deletes the credential and account row.

## 8. Terminal (`src/terminal.rs`)

- One ConPTY session per terminal tab via `portable-pty` (`openpty`, `spawn_command`) running `pwsh.exe` (if installed), Windows PowerShell, `cmd.exe` or Git Bash, selected by workspace override → Settings → auto-detect.
- A reader thread parses output with `vt100::Parser` and forwards raw bytes through a broadcast channel. **ConPTY query replies**: ConPTY clients send `ESC[6n` (cursor position), `ESC[5n` (status), `ESC[c` (device attributes) and OSC 10/11 colour queries and wait for answers; `pty_replies` answers them and writes the reply back to the PTY master. Without this the screen stays blank.
- `TerminalSession` exposes screen snapshots (`with_screen`), writer, resize, kill, and scrollback helpers. `TerminalManager` owns sessions and ids.
- The UI renders the visible VT100 grid cell-by-cell with ANSI/256/RGB colours and an accent cursor block. Keyboard events are encoded to VT sequences by `encode_key` (characters, Ctrl combos, arrows, function keys, Alt prefixes); focus must be on the terminal (`TerminalMsg::Focus`) and the Terminal route active.

## 9. Editor and syntax highlighting

- `EditorState` tracks open files (`EditorFile` with content as `text_editor::Content`, saved text for dirty detection, optional GitHub target `{owner, repo, branch, path, sha}`) and find/replace state.
- Saving writes local files with `std::fs::write` in a blocking task, or commits remote files with `PUT /repos/{o}/{r}/contents/{path}` using the known blob SHA.
- `syntax.rs` uses `syntect` with default syntax sets and themes to produce styled spans for the read-only highlighted preview in the editor, code views and diffs. The editable text area is plain text.

## 10. Updater

- `check_updates_task` reads `settings.update_repo` (`owner/repo`, optional `https://github.com/` prefix stripped; default `Plutonium-Workshop/patchwork`) and asks the GitHub Releases API for the latest release, comparing versions (`version_is_newer`). Asset preference: `*setup.exe`, then any `.exe`, then `.msi`. A background check runs once after startup and then every 24 hours while the app is open; a newer release shows the title-bar update button.
- `download_update_task` streams the asset to `%LOCALAPPDATA%\Patchwork\updates` with a size cap (64 MB) and reports the saved path.
- `install_downloaded_update` (`src/update/self_update.rs`) writes a hidden PowerShell helper (`apply-update.ps1`, UTF-8 with BOM for Windows PowerShell 5.1) and launches it with a hidden `powershell.exe`. Before launching, `validate_installer_file` checks the download: `.exe` files must start with `MZ`, `.msi` files must start with the OLE header; invalid downloads are deleted and reported as a download error instead of closing the app. The helper takes an exclusive lock file (`apply-update.lock`), waits up to 30 s for the current PID to exit, runs `.exe` installers with `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS` (or `msiexec /i <file> /qn /norestart` for `.msi`), logs start, launch errors and the installer exit code, shows a **Patchwork update failed** dialog when the installer exit code is non-zero, resolves the install folder from the Inno uninstall key `{7E2B1F4C-9A3D-4C6E-B0F5-2D8A6C1E4B97}_is1` (preferring the entry whose `DisplayVersion` matches the release version and falling back to the current exe path), restarts Patchwork and deletes the installer, lock and helper. `UpdateMsg::InstallStarted(Ok)` saves settings, closes terminals and stops managed ports before `iced::exit()`; on `Err` the cached package is deleted so the next attempt downloads it again.
- `App::new` calls `cleanup_stale_files` to remove old update packages and helper files while keeping `last-update.log`; it skips cleanup while the helper holds the lock file. The Settings flow confirms first (`PendingAction::InstallUpdate`), downloads and then starts the helper automatically; a failed start clears the downloaded package so **Update and restart** downloads it again.

## 11. Windows integration (`src/windows.rs`)

- `set_app_user_model_id()` sets `Patchwork.Patchwork.Desktop` for the process; `register_protocol_handler()` writes `HKCU\Software\Classes\patchwork` (URL protocol, `shell\open\command` = current exe + `"%1"`) and registers the AUMID.
- `acquire_single_instance()` creates `Local\Patchwork.SingleInstance.Mutex` with `CreateMutexW`; a second instance appends its argument (deep link or `focus`) to `%LOCALAPPDATA%\Patchwork\deeplink.txt` and exits. The running instance polls that inbox every tick.
- `parse_deep_link` understands `patchwork://repo/{owner}/{repo}`, `patchwork://issue/{owner}/{repo}/{n}`, `patchwork://pr/{owner}/{repo}/{n}` (also `/pull/`), `patchwork://clone?url=<encoded>`, `patchwork://settings`, and the literal `focus`.
- `notify(title, body)` raises WinRT toasts through `tauri-winrt-notification`; `system_prefers_dark` reads `AppsUseLightTheme`; `open_in_editor` and `util::reveal_in_explorer`/`open_url` shell out to the configured editor, Explorer or the default browser; `detect_vscode`, `vscode_from_install_dirs`, `find_vscode_in_path` and `open_in_vscode` find and start VS Code for the Home screen's **Open in VS Code** button (the PATH search prefers `code.exe`, `code.cmd` and `code.bat` over the extensionless `code` script, and `.cmd`/`.bat` shims start through `cmd.exe /S /C` with a fully quoted command).
- Project registration is also done by the installer so links work before the first launch.

## 12. Design system

The interface takes inspiration from Google Material 3 while keeping Patchwork's brandmark and accent colors. `theme::Colors` provides layered tonal surfaces (`bg`, `surface`, `elevated`, `hover`, `active`), clear outlines (`border`, `border_strong`), primary and container tones (`accent`, `accent_hover`, `accent_soft`) and semantic colours. Light-theme accents are darkened until filled buttons and accent-colored text on tonal surfaces reach 4.5:1 contrast. `ui::style` defines the shape scale (`RADIUS_XS` 8 for chips, `RADIUS_SM` 12 for inputs, `RADIUS` 16 for cards, `RADIUS_MD` 24 for dialogs and pills) and the widget styles: filled, filled tonal, outlined (`ButtonKind::Outlined`) and text buttons, including pressed fills and neutral disabled fills; pill navigation and tab indicators with state layers; tonal cards; rounded search fields; and elevated dialogs. `ui::common` owns the button foreground colors because Iced child labels carry explicit colors, so disabled buttons use readable secondary text instead of relying on the style alone.

`ui::common` exposes the shared compact page heading (24 px title, optional supporting line and trailing actions, no divider rule), cards, section blocks, inputs, tabs, badges, empty/error states, the modal frame, tooltip-wrapped icon buttons, compact icon-and-label buttons (`btn_icon_sm`) and the repository owner mark (`repo_owner_mark`: the owner's cached avatar image, otherwise a Font Awesome users icon at the requested size). `ui::shell` composes the Material 3-style top app bar (52 px: clickable Home brand, back, compact search, tonal Commands button, bell with unread count, round account avatar button, guest badge and **Sign in** button), the navigation drawer (Font Awesome Free Solid icons, grouped destinations, compact active pill rows, Settings footer and compact sidebar toggle), the 24 px status bar (repository state only, plus a low GitHub API quota warning when needed), toasts, and the breadcrumb shown when the sidebar is hidden. The Dashboard, sign-in screen, command palette, welcome tour and Settings navigation use the same shape and colour tokens and compact spacing.

Home resume and VS Code: `App::recompute_resume_repo` calls `db::pick_resume_repo` with the open repository path, the saved local repository list and a directory check, and caches the row in `App::resume_repo`; it runs at startup and when the open repository or saved list changes (including when the Dashboard loads), so drawing never touches the filesystem. It returns the open repository while its folder exists, otherwise the most recently opened repository (`last_opened > 0`) whose folder exists, so folders that were only detected never count. The Dashboard renders that cached row as a **Where you left off** card with **Open repository** (`LocalMsg::OpenRepo`) and, when `App::vscode` is set, **Open in VS Code** (`LocalMsg::OpenInVscode`). `windows::detect_vscode` checks the default user (`%LOCALAPPDATA%\Programs\Microsoft VS Code\Code.exe`) and system (`%ProgramFiles%\Microsoft VS Code\Code.exe`) install folders and then PATH for `code.exe`, `code.cmd` or `code.bat` (the extensionless `code` shell script is skipped on Windows); detection runs at startup and again when the Dashboard loads. `windows::open_in_vscode` starts the executable for a repository folder, using `cmd.exe /S /C` with a fully quoted command for a `.cmd`/`.bat` shim and `CREATE_NO_WINDOW`.

`icons::icon` accepts both the original Patchwork stroke names (`"repo"`, `"search"`) and Font Awesome names prefixed with `fa-` (`"fa-house"`, `"fa-users"`). Font Awesome SVGs are embedded from `assets/icons/fontawesome/solid/` with `include_str!`; their root `viewBox` is kept and a `fill` colour is injected before caching, so each icon inherits the palette colour. Font Awesome Free 6.7.2 is by Fonticons, Inc. (icons CC BY 4.0); the license is in `assets/icons/fontawesome/LICENSE.txt`.

The welcome tour lives in `ui::tutorial` with `TutorialState`/`TutorialMsg` in `state.rs`. `App::open_tutorial` shows it at step 0; `update::update_tutorial` handles Next/Back/Skip and saves `Settings.tutorial_done` when the user finishes or skips. It opens automatically after a first sign-in (`App::new` restores an existing session or `finish_sign_in` completes login) and every time `LoginMsg::ContinueAsGuest` enters guest mode. It can be reopened with `TutorialMsg::Open` from the Dashboard, Settings → About, or `CommandId::OpenTutorial` in the palette. While open, the keyboard handler gives the tour priority: arrows move, Enter advances and Esc closes; the overlay backdrop swallows mouse clicks. Repository search and repository card views start avatar downloads for returned owners in `update_search`/`update_repos`, and render `common::repo_owner_mark` (15 px in Search results, 16 px in repository cards).

## 13. Extension points

- **New GitHub calls**: add a typed method in the matching `rest_*.rs` or `graphql.rs`, a message variant in `state.rs`, a handler in `update/github_*.rs`, and render it in the screen module. `Load<T>` keeps async states consistent.
- **New screens**: add a `Route` variant, a state struct, `Message` mapping, `update_*` handler, `ui/<screen>.rs` with `pub fn view(app) -> El<'_>`, and one arm in `shell::screen`.
- **New local Git operations**: implement in `git.rs` returning typed data/errors, wrap with `git_task` in `update/local.rs`, add a confirmation via `PendingAction` if destructive.
- **New theme tokens**: extend `theme::Colors` and its `dark()` / `light()` builders; every style derives from `Colors`.
- **New palette commands**: add a `CommandId` variant, handle it in `App::handle_command`, and list it in `App::palette_entries`.
