<p align="center">
  <img src="assets/brandmark/pwblack.png" alt="Patchwork" width="820">
</p>

# Patchwork

Patchwork is a native Windows GitHub client, local Git development platform and Cloudflare manager written in Rust. It combines the day-to-day work of GitHub.com (repositories, issues, pull requests, Actions, notifications, releases, repository templates, gists, search, profiles) with the local Git workflow of GitHub Desktop (changes, branch manager, stash manager, release manager, Git command history, an integrated terminal, a searchable commit graph, repository comparison, a code editor and a command palette) and a Cloudflare workspace for accounts, domains, DNS, Workers, Pages, Tunnels and analytics in one unified application.

The interface is built with [Iced 0.13](https://iced.rs) (native GPU-rendered widgets, no embedded browser), the GitHub integration uses the official REST and GraphQL APIs, and every local Git operation runs the real `git` executable against real repositories. Nothing in the app shows fabricated data: every list, badge and number comes from GitHub, the local repository or the local SQLite database.

> **Verification status:** the project builds and 174 unit tests pass. Earlier in development a debug session loaded live GitHub data and several screens were viewed on screen. The v0.1.5 expansion adds the branch manager, stash manager, release assets and generated notes, repository templates, Git command history, commit search, clone progress, expanded keyboard shortcuts, recent-repository recovery and the Cloudflare manager. These features compile, pass their new unit tests and are wired to real `git`, GitHub REST and official Cloudflare API calls, and are published in release v0.1.5, but the new screens and API write flows were not inspected on screen or exercised against live GitHub/Cloudflare accounts in this session. The v0.1.6 update refreshes the sign-in screen into a minimal full-window layout that follows the website. It is published in release v0.1.6 (tag commit `9fce817`, installer `Patchwork-Setup-0.1.6.exe`), compiles and passes the same 131 unit tests, but the refreshed screen was not viewed on screen in this session. The v0.1.7 update replaces the Dashboard with a minimal website-style landing page (large wordmark and Local, GitHub and Cloudflare buttons) and shortens the sidebar. It is published in release v0.1.7 (tag commit `47a51e9`, installer `Patchwork-Setup-0.1.7.exe`), compiles and passes the same 131 unit tests, but the new Dashboard and sidebar were not viewed on screen in this session. The v1.0.0 update gives the whole interface a Material 3-inspired refresh: layered tonal surfaces, full-pill filled, tonal and outlined buttons, active navigation and tab pills, large page titles with supporting text, rounded search bars and dialogs, a clickable brand home button, a sidebar toggle and current screen name when the sidebar is hidden, and restyled Dashboard, sign-in, command palette and Settings navigation. Light-theme accents are darkened so filled and tonal controls meet 4.5:1 contrast, disabled buttons use readable secondary text, and the top bar, Local, repository and Editor headers fit beside the widest sidebar. It is published in release v1.0.0 (tag commit `ed75fba`, installer `Patchwork-Setup-1.0.0.exe`, 11,331,500 bytes, SHA-256 `0bfe467cdb90d2336d4dc35c3a0ab63cfc9ec2bad1379eb7f27d989120a68060`), compiles and passes 132 unit tests (the 131 existing tests plus the new light-theme contrast test); the refreshed UI was not viewed on screen in this session. The v1.1.0 update replaces the sidebar icons with Font Awesome Free Solid icons, shows each repository owner's avatar (or a Font Awesome users icon when no image is loaded) in repository search results and repository cards that include owner data at the same size as the old repository icon, adds tooltips to top-bar icon buttons, clearer icon buttons on the Dashboard, a guest-mode card and top-bar **Sign in** control, and a six-step welcome tour that opens for first-time users and guests and can be replayed from the Dashboard, Settings → About or Commands (the command palette). It is published in release v1.1.0 (tag commit `9efd729`, installer `Patchwork-Setup-1.1.0.exe`, 11,349,602 bytes, SHA-256 `c6e27f3f04b7c23a8726169109367acc289d477acb9ddc0292b226c2ebea9768`), compiles and passes 139 unit tests (the 132 existing tests plus seven: two for the embedded Font Awesome icon set, four for tutorial content/state and one for the tutorial-completion setting); the updated UI was not viewed on screen in this session. The v1.2.0 update makes the interface less cluttered: a 52 px top bar without the help button and with an avatar-only account button, a sidebar whose compact rows fit every destination plus Settings and a collapse button at 900 px height, a 24 px status bar that shows only repository state and a low API quota warning, compact page headings without divider rules, decluttered Local, Branches, Stashes, Repositories, Workspace, Editor, Settings, Notifications, Issues, Pull requests, Activity, Templates, Social, History, Compare, Actions, Cloudflare and remote repository screens, a short-name repository picker, and a compact command palette. The welcome tour now points to Commands for keyboard shortcuts. The brand kit assets from the previous commit are included under `brandkit/`. It is published in release v1.2.0 (tag commit `9b9f7ff`, installer `Patchwork-Setup-1.2.0.exe`, 11,316,760 bytes, SHA-256 `0416e7a7e7c103ff89a2d042e8623faefa4c3e8de5d791d04ee2aac1ee811e5e`), compiles and passes 143 unit tests (the 139 existing tests plus four for the repository picker labels); the main decluttered screens were viewed in a debug build at 1440×930 in the Midnight theme, while other screens, hover tooltips, light themes and the minimum window size were not re-viewed. The v1.3.0 update adds a multi-line Markdown composer for new issues and pull requests, applied editor, terminal and Git identity settings, Local Git init, remotes, tags, Undo last commit and rebase/cherry-pick/revert start/continue/abort flows, automatic palette focus and `Ctrl+P` quick open, background update checks with a title-bar install button, pull request line and line-range review comments with suggested changes and pending review batching, Actions `workflow_dispatch` inputs with live logs and artifacts, workspace batch actions, editor Markdown preview, go-to-line and save all, terminal search, row-range selection copy, font size and the Space key fix, Cloudflare DNS import/export, bulk edits, Pages rollback and tunnel routes, clone branch/depth/submodule options, Projects v2 editing, a 12-destination sidebar with hub tabs, and brand-kit marks, wordmark and icons. It is published in release v1.3.0 (tag commit `e04237a`, installer `Patchwork-Setup-1.3.0.exe`, 11,454,174 bytes, SHA-256 `d3940d5753d730c1a1f0520c1bd1e0fb894756710f9b62384aff03acc7fbe552`), compiles and passes 171 unit tests (143 existing plus 28 new); in a debug build at 1440×930 the compact sidebar, hub tabs, quick open with a focused search box, Dashboard brand wordmark and terminal were viewed, including typing `echo hello` with Space, while other new panels and live GitHub, Cloudflare and update-install actions were not viewed or run. The Restore workspace toggle is still saved but does not control startup. See [docs/IMPLEMENTATION_TRACKER.md](docs/IMPLEMENTATION_TRACKER.md) for an honest per-feature status. Users on v0.1.2 or v0.1.3 must install v0.1.4 or later manually once, because their built-in updater contains the duplicate `Accept` header bug fixed in v0.1.4. Windows may show a SmartScreen warning on first install because the installer is not code-signed; the code is open source.

## Feature highlights

- **GitHub authentication** — **Sign in with GitHub** button (OAuth Device Flow using a built-in or saved OAuth App client ID), personal access token fallback, multiple accounts, switching, sign-out, scope display and expiry banner. Tokens are stored only in Windows Credential Manager and are never written to logs, settings or the database.
- **Material 3-inspired interface** — layered tonal surfaces with clear outlines, full-pill filled, tonal, outlined and text buttons, active navigation and tab pills, compact page headings with supporting text, rounded search bars and dialogs, and shared card, field and badge shapes across the app.
- **Calm, compact layout** — a 52 px top bar (brand, back, search, Commands, bell and avatar-only account button), a sidebar that fits every destination with Settings and a compact collapse button at 900 px window height, and a 24 px status bar that shows only repository state and a low GitHub API quota warning. Page headers drop divider rules and duplicated actions, and Local, Branches, Stashes, Repositories, Settings, Workspace, Editor and the command palette use tighter spacing and shorter helper text. The sidebar has 12 destinations in four groups (Home, GitHub, Local, Tools) with hub tabs for Repositories | Templates, Issues | Pull requests, Local changes | Branches | Stashes, and History | Compare | Command history. The top bar mark, Dashboard wordmark and window and installer icons use the brand-kit assets.
- **Easy navigation** — the sidebar has grouped destinations with Font Awesome Free Solid icons and an accent-colored active pill, the Patchwork brand opens Home, and the footer keeps Settings beside a compact sidebar toggle with a tooltip. When the sidebar is hidden, the top bar shows a sidebar button and the current screen name with a chevron. Icon-only buttons show short hover tooltips.
- **Dashboard** — minimalist landing page with the large Patchwork wordmark, a short **Choose where to work** line and three Material 3-style buttons with icons: **Continue locally** (Local Git), **Continue with GitHub** (Repositories) and **Continue with Cloudflare** (Cloudflare manager). Guests see a card with a **Sign in** button, and a **New here? Take the 6-step tour** button reopens the tour.
- **Welcome tour** — a six-step overlay that opens automatically after a first sign-in and when continuing as a guest. It explains navigation, GitHub, local Git, tools and help, with Back/Next/Skip buttons, progress segments and arrow/Enter/Esc keys. Finishing or skipping is saved in settings; reopen it from the Dashboard, Settings → About or Commands (the command palette). The tour copy was updated for the removed top-bar help button; the tour itself was not re-viewed after that change.
- **Repositories** — browse, search, create, delete, archive, fork, star, watch, edit settings/topics, manage collaborators, branches, tags, transfer, webhooks, deploy keys, Actions secrets and variables. The repository list filters by organization and sorts by relevance, recent update, stars or name.
- **Repository browser** — file tree navigation, file previews (text, image, binary, too large), syntax highlighting, rich Markdown rendering (inline emphasis, tables, task lists, code blocks with copy, quotes, downloaded images and SVG badges, relative links resolved), file history, raw view, create/edit/delete/upload, commit history and commit details with diffs, releases, and Projects v2 with add item, status move and field editing.
- **Issues** — global list and detail view with search and open/closed/all filters, create/edit/close/reopen, comments, labels, milestones, assignees, issue templates, timeline, linked PR events and reactions. New issues use a multi-line Markdown composer with preview, drag-and-drop or picked attachments and height controls.
- **Pull requests** — open, closed, merged and draft pull request lists; create (draft/template), conversation, files and diffs, commits, checks, reviews (approve, request changes, comment), inline review comments, review threads (resolve/reply via GraphQL), merge (merge commit, squash, rebase), update branch, draft toggle, labels, reviewers, assignees and milestone metadata. Files changed supports line and multi-line review comments, optional suggested-change blocks, and batching comments into a pending review.
- **Releases** — browse releases with notes and metadata; create, edit and delete releases with tag/target branch suggestions and draft/prerelease flags; upload, download and delete release assets; generate release notes from commits and merged pull requests since a previous tag.
- **Branch manager** — local and remote-tracking branch lists, current branch summary, visual local→upstream relationships, ahead/behind counts, filter, create, switch, checkout remote, rename, delete with unmerged safeguards, force delete confirmation, upstream tracking, push/pull/publish, compare, merge and remote-tracking ref cleanup.
- **Stash manager** — create stashes with custom messages and optional untracked files, timestamps, inline diff view, apply/pop/drop, and conflict handling that keeps the stash and points to Local changes.
- **Repository templates** — search GitHub repositories with `template:true` and generate new repositories from them, plus built-in and custom local project templates with README, `.gitignore`, license and extra files.
- **Git command history** — records Git operations run through Patchwork with command, redacted invocation, repository, status, timestamp and output; search and All/Succeeded/Failed filters; credentials and sensitive arguments are redacted.
- **Commit search** — History searches commit messages through `git log` with author, date range and all-refs filters; matching commits open details, changed files and diffs.
- **Clone progress and recent repositories** — background clone with download progress, stage, destination, cancellation and cleanup, with branch, shallow depth and submodule options in the clone dialog; recent local repositories show moved/deleted folders and offer Locate or Remove.
- **Cloudflare manager** — dedicated sidebar section with API token accounts stored in Windows Credential Manager, account switching, domain/zone overview, DNS record CRUD with proxy toggle and TTL, Workers, Pages projects and deployments, Tunnels with a routes overview, analytics charts with time ranges, permission guidance and confirmation dialogs. Domains & DNS adds import (BIND, CSV and JSON with preview) and BIND export plus bulk proxy and delete edits; Pages adds deployment rollback.
- **Actions** — workflows, runs, jobs, steps and logs with live refresh, manual `workflow_dispatch` inputs, artifact browsing and download, cancel, rerun all, rerun failed, enable/disable.
- **Notifications** — list with filters, mark read/unread/all, unsubscribe, background polling with native Windows toasts for new unread items.
- **Search** — repositories, code, issues/PRs, users and commits through GitHub's Search API. Repository results and repository cards in Mine, Starred and Explore show the owner's GitHub avatar when loaded, or a Font Awesome users icon otherwise, at the same size as the old repository icon. Recent cards show the users icon because recent history stores no avatar URL.
- **Social** — user profiles with real GitHub avatars and profile README rendering, followers/following, follow/unfollow, gists (create, edit, delete, star, comments) and organizations (detail, repositories, members, teams).
- **Local Git** — automatic detection of Git repositories in the GitHub folder (default `Documents\GitHub`, editable in Settings → Git), a Local repository list with back/All repositories navigation, missing-folder recovery and last-opened restore, clone with progress and cancellation, add existing, status, stage/unstage/discard, commit/amend, branch manager, stash manager, merge conflict resolution, fetch, pull (merge/rebase/ff-only), push, force push with lease, tags, remotes, per-repo identity, initialize a repository, add a remote, create a tag, Undo last commit, start/continue/abort rebase, cherry-pick and revert, open in Explorer/editor/terminal/browser.
- **Developer tools** — unified workspaces with per-repo status, a port manager with open-port scanning, quick dev commands (`npm run dev`, `python -m http.server 8000` and presets) and cloudflared quick tunnels, integrated ConPTY terminal with multiple sessions, VT100 rendering, searchable scrollback, row-range selection copy and configurable font size, an auto-focused command palette with `Ctrl+P` quick open, interactive commit graph with blame, repository comparison (unified and side-by-side), developer activity, workspace batch actions (Fetch all, Pull all, saved command, Open all in editor/terminal), and an integrated editor with highlighted or Markdown preview, go-to-line, save all and find/replace.
- **Windows integration** — native Windows title bar with standard window controls, large and small taskbar icons applied at runtime from the brand-kit ICO (plus AUMID icon resource), single-instance enforcement with argument hand-off, `patchwork://` deep links, AppUserModelID, WinRT toasts, native file dialogs, Windows Credential Manager, system theme awareness, and a GitHub Releases–based updater with a background check every 24 hours by default and a title-bar update button.

## Design palette

<p align="center">
  <img src="assets/brandmark/pwblacklogo.png" alt="Patchwork brandmark" width="190">
</p>

Colours come from the brandmark in `assets/brandmark/` (near-black canvas, soft white wordmark, mint dot). The default theme (`Patchwork Dark` in `src/theme.rs`) uses:

| Token | Value | Use |
|---|---|---|
| Background | `#08090A` | Window and content background |
| Surface | `#0E1113` | Cards, sidebar |
| Elevated | `#15191C` | Dialogs, inputs on cards |
| Hover / Active | `#1B2024` / `#22282D` | Interaction states |
| Text | `#EDF2F0` | Primary text |
| Text secondary / muted | `#A3AEAB` / `#6B7674` | Labels, metadata |
| Accent (Mint) | `#9CD3C0` | Primary actions, links, focus |
| Text on accent | `#071410` | Text on accent fills |
| Success / Danger / Warning / Info / Purple | `#6FD08C` / `#F07178` / `#E8B45A` / `#7AA2F7` / `#B69CF5` | Badges and diffs |
| Diff add / delete / hunk | `#8FE3AC` on `#10291D`, `#F58A92` on `#32181B`, `#8FB8CE` on `#15232C` | Code diffs |

Additional themes: Midnight, Graphite, Patchwork Light, and Follow Windows (reads `AppsUseLightTheme`). Five accent colours: Mint, Sky, Violet, Amber, Rose. UI font is Segoe UI; monospace is Cascadia Mono (falls back to the system monospace font).

## Quick start

Prerequisites: Rust stable (1.80+), Git for Windows in `PATH`, and a C compiler (the bundled SQLite in `rusqlite` compiles from source). See [docs/BUILD.md](docs/BUILD.md).

```sh
cargo build
cargo run
cargo test
```

To override which Git executable Patchwork uses, set `PATCHWORK_GIT` to the full path of `git.exe`.

## Signing in

1. **Sign in with GitHub** (default): press **Sign in with GitHub** on the sign-in screen. Patchwork requests a device code, copies the short code to your clipboard, opens `https://github.com/login/device` in your browser and finishes sign-in when you approve Patchwork. No token to paste and no setup. This uses GitHub's Device Flow with Patchwork's built-in OAuth App client ID (`BUILTIN_CLIENT_ID` in `src/auth/mod.rs`) and no client secret.
2. **Personal access token**: choose **Use a personal access token instead**, paste a token and press **Sign in** (or press Enter in the token field). **Create a token on GitHub** opens the token form with the recommended scopes pre-selected. Patchwork validates the token against `GET /user` and stores it in Windows Credential Manager.

Tokens from both methods are stored only in Windows Credential Manager.

**Using your own OAuth App (optional):**

1. Open <https://github.com/settings/developers> (or the organization's **Settings → Developer settings**) and choose **OAuth Apps → New OAuth App**. Create it under the account or organization that owns Patchwork.
2. **Application name:** `Patchwork`. **Homepage URL:** `https://github.com/Plutonium-Workshop/patchwork`. **Authorization callback URL:** `http://127.0.0.1` (Device Flow does not use the callback URL, but GitHub requires a value).
3. Choose **Register application**. On the app page, tick **Enable Device Flow** and confirm.
4. Copy the **Client ID** (public, for example `Ov23li…`). No client secret is needed.
5. To use your own app instead of the built-in one, put its client ID in `BUILTIN_CLIENT_ID` in `src/auth/mod.rs`, or build with `PATCHWORK_GITHUB_CLIENT_ID=<client id>` (this takes priority over the built-in ID).

A client ID is public, not a secret. Patchwork chooses the client ID in this order: a saved override in Settings → Accounts → GitHub sign-in app, the built-in app, then a client ID typed on the sign-in screen. Builds without a built-in client ID keep the Client ID field on the sign-in screen so a wrong ID can be corrected.

Scopes requested by both methods: `repo read:org gist notifications workflow read:user user:email`. Some actions need more on a classic PAT (for example `delete_repo` for deleting repositories, `user:follow` for following users, `admin:org` for organisation administration).

## Security

- Access tokens live only in Windows Credential Manager under the service `Patchwork.GitHub`. The SQLite database stores account metadata (login, name, avatar URL, scopes, credential reference) and never the token.
- The token wrapper `auth::Secret` redacts itself in `Debug` output; tokens are not written to logs or panics.
- GitHub Actions secrets are sealed client-side with libsodium `crypto_box` using the repository public key before upload.
- Local Git commands run non-interactively (`GIT_TERMINAL_PROMPT=0`, no editor prompts) and paths from API data are validated before writing files.

## Documentation

- [docs/IMPLEMENTATION_TRACKER.md](docs/IMPLEMENTATION_TRACKER.md) — feature-by-feature status, limitations and test results
- [docs/USER_GUIDE.md](docs/USER_GUIDE.md) — how to use each screen, shortcuts and workflows
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — module map, data flow, storage schema, integration details
- [docs/GITHUB_API.md](docs/GITHUB_API.md) — REST/GraphQL usage, scopes, rate limits, genuine API limitations
- [docs/BUILD.md](docs/BUILD.md) — toolchains, building, testing, packaging and troubleshooting
- [scripts/release.ps1](scripts/release.ps1) — release automation: after committing on `main`, builds a new installer, bumps the version, pushes and publishes a GitHub release with a change summary
- [docs/TESTING.md](docs/TESTING.md) — unit test coverage, what was verified, manual end-to-end checklist
- [`index.html`](index.html) — minimal landing page for GitHub Pages: the Patchwork brandmark with **Download** and **Source** buttons; Download resolves the latest Windows installer from the GitHub release of `Plutonium-Workshop/patchwork`

## License

Patchwork is free software licensed under the **GNU Affero General Public License v3.0 or later** (`AGPL-3.0-or-later`). See [LICENSE](LICENSE).

## Third-party notices

The sidebar and several controls use icons from **Font Awesome Free 6.7.2** by Fonticons, Inc. (https://fontawesome.com). The bundled SVG files are licensed under CC BY 4.0; the full Font Awesome Free license text is in [assets/icons/fontawesome/LICENSE.txt](assets/icons/fontawesome/LICENSE.txt).
