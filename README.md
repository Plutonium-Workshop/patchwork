<p align="center">
  <img src="assets/brandmark/pwblack.png" alt="Patchwork" width="820">
</p>

# Patchwork

Patchwork is a native Windows GitHub client and local Git development platform written in Rust. It combines the day-to-day work of GitHub.com (repositories, issues, pull requests, Actions, notifications, releases, gists, search, profiles) with the local Git workflow of GitHub Desktop, and adds workspaces, an integrated terminal, a commit graph, repository comparison, a code editor and a command palette in one unified application.

The interface is built with [Iced 0.13](https://iced.rs) (native GPU-rendered widgets, no embedded browser), the GitHub integration uses the official REST and GraphQL APIs, and every local Git operation runs the real `git` executable against real repositories. Nothing in the app shows fabricated data: every list, badge and number comes from GitHub, the local repository or the local SQLite database.

> **Verification status:** the project builds and 72 unit tests pass. The debug executable was run and inspected on screen earlier in development: a signed-in session loaded live GitHub data (account avatar and repository list), and the Ports & tunnels screen, command palette and a repository modal were viewed. Most screens and all GitHub write actions were not exercised. The v0.1.3 bug fixes (pinned repository names, non-ASCII text shaping, contribution and pinned error states, Markdown images and SVG badges, the Windows taskbar icon, automatic detection of Git repositories in the clone folder and the Local list navigation) compile, pass their unit tests and are published in release v0.1.3, but these new screens and the taskbar icon were not viewed on screen. The v0.1.4 fix repairs the updater download: the GitHub client sent two `Accept` headers, so GitHub returned release metadata JSON instead of the installer `.exe`. Updates now download the real installer, check that it is a valid Windows installer before closing, and show an error if installation fails. This is published in release v0.1.4. Users on v0.1.2 or v0.1.3 must install v0.1.4 manually once, because their built-in updater contains this bug. See [docs/IMPLEMENTATION_TRACKER.md](docs/IMPLEMENTATION_TRACKER.md) for an honest per-feature status. Windows will bring up the safescreen on the first install (this being a false positive) because we have not filed for a license. However, the code is fully open source and you are welcome to look at every nook and cranny to make sure everything is up to par and safe!

## Feature highlights

- **GitHub authentication** — personal access tokens and OAuth Device Flow, multiple accounts, switching, sign-out, scope display and expiry banner. Tokens are stored only in Windows Credential Manager and are never written to logs, settings or the database.
- **Dashboard** — activity feed with filters, pinned repositories (GraphQL), contribution calendar, trending repositories (via the Search API — GitHub has no trending API), recently visited repositories and a notifications summary.
- **Repositories** — browse, search, create, delete, archive, fork, star, watch, edit settings/topics, manage collaborators, branches, tags, transfer, webhooks, deploy keys, Actions secrets and variables. The repository list filters by organization and sorts by relevance, recent update, stars or name.
- **Repository browser** — file tree navigation, file previews (text, image, binary, too large), syntax highlighting, rich Markdown rendering (inline emphasis, tables, task lists, code blocks with copy, quotes, downloaded images and SVG badges, relative links resolved), file history, raw view, create/edit/delete/upload, commit history and commit details with diffs, releases, and read-only Projects v2.
- **Issues** — global list and detail view with create/edit/close/reopen, comments, labels, milestones, assignees, issue templates, timeline, linked PR events and reactions.
- **Pull requests** — list, create (draft/template), conversation, files and diffs, commits, checks, reviews, inline review comments, review threads (resolve/reply via GraphQL), merge (merge commit, squash, rebase), update branch, draft toggle.
- **Actions** — workflows, runs, jobs, steps and logs, cancel, rerun all, rerun failed, enable/disable.
- **Notifications** — list with filters, mark read/unread/all, unsubscribe, background polling with native Windows toasts for new unread items.
- **Search** — repositories, code, issues/PRs, users and commits through GitHub's Search API.
- **Social** — user profiles with real GitHub avatars and profile README rendering, followers/following, follow/unfollow, gists (create, edit, delete, star, comments) and organizations (detail, repositories, members, teams).
- **Local Git** — automatic detection of Git repositories in the clone folder, a Local repository list with back/All repositories navigation and last-opened restore, clone, add existing, init (backend), status, stage/unstage/discard, commit/amend, branches (create, switch, rename, delete, publish, merge), merge conflict resolution, fetch, pull (merge/rebase/ff-only), push, force push with lease, stashes, tags, remotes, per-repo identity, open in Explorer/editor/terminal/browser.
- **Developer tools** — unified workspaces with per-repo status, a port manager with open-port scanning, quick dev commands (`npm run dev`, `python -m http.server 8000` and presets) and cloudflared quick tunnels, integrated ConPTY terminal with multiple sessions and VT100 rendering, command palette, interactive commit graph with blame, repository comparison (unified and side-by-side), developer activity, integrated editor with highlighted preview and find/replace.
- **Windows integration** — native Windows title bar with standard window controls, large and small taskbar icons applied at runtime from the brandmark's ICO (plus AUMID icon resource), single-instance enforcement with argument hand-off, `patchwork://` deep links, AppUserModelID, WinRT toasts, native file dialogs, Windows Credential Manager, system theme awareness, GitHub Releases–based updater.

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

1. **Personal access token** (recommended for a first run): create a token at <https://github.com/settings/tokens> with the scopes you need. Patchwork validates it against `GET /user` and stores it in Windows Credential Manager.
2. **OAuth Device Flow**: Patchwork ships no OAuth client secret, so enter the client ID of your own GitHub OAuth App (Settings → Developer settings → OAuth Apps). Patchwork requests a device code, opens the verification page and polls until you authorise.

Scopes requested by the Device Flow: `repo read:org gist notifications workflow read:user user:email`. Some actions need more on a classic PAT (for example `delete_repo` for deleting repositories, `user:follow` for following users, `admin:org` for organisation administration).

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
