# Patchwork — Implementation Tracker

Central, honest status of every feature area in the product specification.

## Status legend

| Status | Meaning |
|---|---|
| NOT STARTED | No implementation exists (reason given). |
| IN PROGRESS | Partially implemented or wired but incomplete. |
| IMPLEMENTED | Code exists, compiles, and is wired to real APIs/commands, but was **not** executed successfully against the live target. |
| TESTING | Automated tests exist for the isolated logic, but the full user workflow was not verified live. |
| VERIFIED | The actual functionality was executed successfully in this project (automated test against a real local Git repo / real ConPTY, or a real run). |
| BLOCKED | Cannot be completed with a supported official API/mechanism (reason given). |

## Verification snapshot (this session)

| Check | Result |
|---|---|
| `cargo build` (GNU toolchain, rust-lld, bundled SQLite) | Passed after the final edits. Debug binary at `target/debug/patchwork.exe`; release binary at `target/release/patchwork.exe` (38,623,232 bytes for the v0.1.3 release; 37,857,792 bytes for v0.1.2; earlier 0.1.0 build was 37,761,024 bytes). |
| `scripts/make-icon.ps1` | Passed; ran `examples/mkicon.rs` and wrote `assets/logo-mark.png`, `assets/icon-256.png`, `assets/icon.ico`. |
| `cargo test` | **70 passed, 0 failed** on 2027-01-01 after the v0.1.3 fixes (unit tests; see [TESTING.md](TESTING.md) for the exact list). |
| Git console windows | Every Git process is built by `git::git_command()` with Windows `CREATE_NO_WINDOW` and the non-interactive environment; all unit tests run real Git commands through it and pass, and the release binary rebuilt cleanly. A GUI-subsystem test binary calling `Git::fetch` on this repository succeeded while a window watcher (25 ms poll for 15 s) saw no console window; the full app was not restarted for a live check because an earlier instance was still open. |
| Debug launch | Process started, window `Responding = True`, `stderr` log empty throughout the run. A saved signed-in account was active. |
| On-screen checks | **Partial.** Viewed: Settings (Appearance), Ports & tunnels, Repositories, Local changes, History, command palette, New repository modal, header and sidebar. Ports & tunnels showed 28 real TCP listeners; a `python -m http.server 8000` preset started from the screen was matched to `:8000`, streamed output, and **Stop** closed the port; palette and modal opened and closed cleanly with closing snapshots cleared; History split panes rendered with the local repository open. Mid-animation frames were not captured. Other screens were not inspected. The v0.1.3 changes (pinned names, text shaping, contribution/pinned error states, Markdown images and SVG badges, runtime taskbar icon, clone-folder repository detection and Local list navigation) were not viewed on screen. The earlier in-place update, Ports folder picker, port filter and Stage all button changes were also not viewed on screen. |
| Live GitHub account | **Partial.** The signed-in debug session loaded the live repository list, account avatar and rate-limit counts. Write actions and other API flows were not executed live. |
| Installer build | Inno Setup 6.7.3 installed per-user (`%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`). The live release runs built `dist/Patchwork-Setup-0.1.3.exe` (10,801,784 bytes, SHA-256 `6a7f71037b27d78336ac94c425d07536236b83703cdc0f9039fd337f6e993049`) and `dist/Patchwork-Setup-0.1.2.exe` (10,655,778 bytes, SHA-256 `73abf4844fcff995fa637ff48ac5ae08abcfed164ce230c8bb1f2dd405f5649a`); an earlier `scripts/package.ps1 -SkipBuild` run compiled `dist/Patchwork-Setup-0.1.0.exe` (10,638,379 bytes). |
| Installer test | Silent per-user install into a temp folder exited 0 and placed `patchwork.exe` (37,761,024 bytes, the 0.1.0 release binary at the time of that test), `LICENSE`, `README.md`, `icon.ico` and `unins000.exe` there, with uninstall entry `Patchwork 0.1.0` and the `patchwork://` command pointing at the installed exe. The installed app started and responded; the uninstaller exited 0 and removed the folder, uninstall entry and `patchwork://` keys. The v0.1.3 and v0.1.2 installers were not test-installed. |
| Landing page (`index.html`) | Viewed in Chromium at 1281×720: the big brandmark loads, only Download and Source are visible, no overflow, Download resolved to the latest release installer, Source links to the repository, console empty. At 390×780 the layout was measured: brandmark 343 px wide, both buttons centered on one row, no overflow. |
| Release script (`scripts/release.ps1`) | **VERIFIED live (v0.1.3 and v0.1.2).** Syntax check, `-DryRun` and 189 assertions passed in Windows PowerShell 5.1 (78 helper, 77 end-to-end, 34 version edge-case) using temporary repositories, a local bare `origin` and a mock GitHub API. On 2027-01-01 the script ran live with `-Version 0.1.2`: 62 unit tests passed, `scripts/package.ps1` built `dist\Patchwork-Setup-0.1.2.exe` (10,655,778 bytes, SHA-256 `73abf4844fcff995fa637ff48ac5ae08abcfed164ce230c8bb1f2dd405f5649a`), it committed `Release v0.1.2` (`f9341c7`), pushed `main` and tag `v0.1.2`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.2 with the installer asset uploaded. The release notes were then replaced with a clear change summary. On the same day the script ran again with `-Version 0.1.3`: 70 unit tests passed, `scripts/package.ps1` built `dist\Patchwork-Setup-0.1.3.exe` (10,801,784 bytes, SHA-256 `6a7f71037b27d78336ac94c425d07536236b83703cdc0f9039fd337f6e993049`), it committed `Release v0.1.3` (`6cc7f03`), pushed `main` and tag `v0.1.3`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.3 with the installer asset uploaded. The release notes were then replaced with a curated bug-fix summary. |
| Icon assets | `assets/logo-mark.png`, `assets/icon-256.png` and `assets/icon.ico` generated from `assets/brandmark/pwblacklogo.png` by `examples/mkicon.rs`; `icon-256.png` inspected, in-app header not viewed on screen. |

GitHub feature screens are not marked VERIFIED against a live account; the landing page row covers only page rendering and reading the latest installer link from the public releases API.

---

## 1. Authentication and account management

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Personal access token sign-in | IMPLEMENTED | `src/update/auth.rs`, `src/ui/login.rs` | `GET /user` validates the token | Token scopes as granted by the user; recommended `repo read:org gist notifications workflow read:user user:email` | Not run against a live token | — |
| OAuth Device Flow | IMPLEMENTED | `src/auth/mod.rs` (`request_device_code`, `poll_device_token`), `src/update/auth.rs`, `src/ui/login.rs` | `POST https://github.com/login/device/code`, `POST https://github.com/login/oauth/access_token` | Scopes above | Patchwork ships no OAuth client secret; the user supplies their own OAuth App client ID | Error mapping unit-tested (`token_response_error_mapping`) |
| Secure credential storage | IMPLEMENTED | `src/auth/mod.rs` (`store_token`, `load_token`, `delete_token`) using `keyring` (`windows-native`) | Windows Credential Manager, service `Patchwork.GitHub`, target `account-<github user id>` | n/a | Unit tests do not touch the real Credential Manager | `Secret` Debug redaction unit-tested |
| Multiple accounts, switching, sign-out | IMPLEMENTED | `src/db.rs` (`accounts` table, metadata only), `src/update/auth.rs`, `src/ui/login.rs`, `src/ui/settings.rs` | SQLite + Credential Manager + in-memory GitHub session | n/a | Switching resets account-scoped UI state; not exercised live | `settings_and_accounts_roundtrip` (DB) |
| Scope display and refresh | IMPLEMENTED | `src/auth/mod.rs` (scope header parsing), `src/update/auth.rs` (`refresh_active_scopes`), `src/ui/settings.rs` | `X-OAuth-Scopes` response header | n/a | Refresh is only triggered by sign-in; the helper exists but no dedicated button calls it after sign-in | `scope_list` / `has_scope` in `db.rs` |
| Permission-aware errors | TESTING | `src/github/mod.rs` (`ApiError`, `user_message`), `src/update/mod.rs` (`api_err`) | HTTP status → actionable message | n/a | Live 403/404/422 handling not exercised | `error_messages_are_actionable` |
| Token expiry handling | IMPLEMENTED | `AUTH_EXPIRED` flag set on HTTP 401 (`src/github/mod.rs`), banner in `src/ui/login.rs`, dismiss command | HTTP 401 detection | n/a | Banner shown; no silent re-auth | — |
| Token refresh | BLOCKED | — | GitHub OAuth Apps issue non-expiring user tokens and no refresh token, so there is nothing to refresh | n/a | Would require GitHub App expiring tokens and a token-exchange backend | — |

## 2. Dashboard

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Activity feed | IMPLEMENTED | `src/ui/dashboard.rs`, `src/update/github_a.rs` | `GET /users/{login}/received_events` (REST) | `read:user` (public events readable without) | GitHub events are delayed/cached by GitHub; filter tabs filter the loaded feed client-side | `event_summaries` |
| Pinned repositories | IMPLEMENTED | `src/github/graphql.rs` (`pinned_repos`), `src/ui/dashboard.rs` (`pinned_card`), `src/ui/social.rs` (`pinned_card`) | GraphQL `pinnedItems` | `read:user` | GraphQL-only capability. GraphQL structs now deserialize camelCase fields, so cards show `owner/name` and `★` counts. A failed request shows an error box on Profile and keeps the popular-repositories fallback on Dashboard | `graphql_camel_case_fields_deserialize` |
| Contribution calendar | IMPLEMENTED | `src/github/graphql.rs` (`contribution_calendar`), `src/ui/dashboard.rs`, `src/ui/social.rs` | GraphQL contribution calendar | `read:user` | GraphQL-only capability. Contributions are stored as `Option<Result<…>>`; a failed request shows an error box instead of 0 contributions | `graphql_camel_case_fields_deserialize` |
| Trending repositories | IMPLEMENTED | `src/update/github_a.rs` → Search API | `GET /search/repositories` (recently created, stars-sorted) | none (rate-limited unauthenticated; authenticated when signed in) | **No official trending API exists.** Patchwork approximates trending through the Search API and labels it as such | — |
| Notifications summary | IMPLEMENTED | `src/update/github_b.rs` poll results, `src/ui/dashboard.rs` | `GET /notifications` | `notifications` | Client-side polling | — |
| Recently visited repositories | VERIFIED (storage) / IMPLEMENTED (UI) | `src/db.rs` (`recent_repos`), `src/ui/dashboard.rs` | SQLite | n/a | — | `recent_repos_are_ordered_by_visit` |

## 3. Repository management

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| List own / starred / org repositories, search, explore | IMPLEMENTED | `src/ui/repos.rs`, `src/update/github_a.rs` | `GET /user/repos`, `GET /users/{u}/starred`, `GET /search/repositories` | `repo` | Pagination handled by API helper | — |
| Repository list organization filter and sort | IMPLEMENTED | `src/ui/repos.rs` (`matches_filter`, `filter_and_sort`, `relevance_score`), `ReposMsg::{SetOrgFilter, SetSort}` | Client-side over the loaded repositories | n/a | Organization options come from owners in the loaded list; relevance is a local weighted score (name, topics, language, owner/full name, description, stars) | — |
| Create repository | IMPLEMENTED | `src/ui/modals.rs` (`Modal::CreateRepo`), `src/update/misc.rs` | `POST /user/repos` | `repo` | — | — |
| Delete repository | IMPLEMENTED | Remote Settings tab + confirmation | `DELETE /repos/{owner}/{repo}` | `delete_repo` (classic PAT) or admin rights | GitHub may reject with 403; error shown | — |
| Archive / unarchive | IMPLEMENTED | Remote Settings tab | `PATCH /repos/{owner}/{repo}` (`archived`) | `repo` (admin) | — | — |
| Fork | IMPLEMENTED | Remote header | `POST /repos/{owner}/{repo}/forks` | `repo` | — | — |
| Star / unstar | IMPLEMENTED | Remote header, repo cards | `PUT/DELETE /user/starred/{owner}/{repo}` | `repo` (public repos: none) | — | — |
| Watch / unwatch | IMPLEMENTED | Remote header | `PUT/DELETE /repos/{owner}/{repo}/subscription` | `repo` | — | — |
| Repository general settings | IMPLEMENTED | Remote Settings tab | `PATCH /repos/{owner}/{repo}` | `repo` (admin) | — | — |
| Topics | IMPLEMENTED | Remote Settings tab | `PUT /repos/{owner}/{repo}/topics` | `repo` (admin) | — | — |
| Collaborators and permissions | IMPLEMENTED | Remote Settings tab | `GET/PUT/DELETE /repos/{owner}/{repo}/collaborators/{user}` | `repo` (admin) | Invitations pending acceptance appear as such from the API | — |
| Branches | IMPLEMENTED | Remote Branches tab | `GET/POST/DELETE /repos/{owner}/{repo}/branches`, rename via API | `repo` | — | — |
| Tags | IMPLEMENTED | Remote Tags tab, local Tags tab | `GET/POST/DELETE /repos/{owner}/{repo}/git/refs`, local `git tag` | `repo` | — | — |
| Transfer repository | IMPLEMENTED | Remote Settings danger zone → `Modal::Prompt` (`PromptAction::TransferRepo`) | `POST /repos/{owner}/{repo}/transfer` | `repo` | GitHub sends a transfer request that the new owner must accept | — |
| Webhooks, deploy keys, secrets, variables | IMPLEMENTED | Remote Settings tab + modals (`Webhook`, `DeployKey`, `Secret`, `Variable`) | `GET/POST/PATCH/DELETE /repos/{o}/{r}/hooks`, `/keys`, `/actions/secrets`, `/actions/variables` | `repo` (admin); secrets need repo public key | Secret values are sealed with libsodium `crypto_box` (`src/github/sealed_box.rs`); values are write-only and never shown again | `sealed_box_roundtrip`, `sealed_box_rejects_bad_key` |

## 4. Repository browsing

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| File explorer with directory navigation and branch picker | IMPLEMENTED | `src/ui/remote.rs` (Code tab), `src/update/github_a.rs` | `GET /repos/{o}/{r}/contents/{path}?ref=`, `GET /repos/{o}/{r}/git/trees` | `repo` for private repos | — | — |
| File previews (text, image, binary, too large) | IMPLEMENTED | `RemoteFileView`, `RemoteFileContent` | `GET /repos/{o}/{r}/contents/{path}` (base64) | `repo` for private | Images are decoded in memory from the API response; remote Markdown images and SVG badges are fetched and rendered by `md_images` | `content_decoding_ignores_newlines`, `md_images::tests` |
| Syntax highlighting | TESTING | `src/syntax.rs` (`syntect`, fancy-regex), `src/ui/remote.rs`, history/compare/editor preview | Local syntect syntax sets | n/a | Read-only viewer and editor preview only; the editable text area itself is plain text | `rust_code_is_highlighted_with_multiple_colors`, `unknown_extension_falls_back_to_plain_text`, `highlighter_tracks_multiline_state` |
| README / Markdown rendering | IMPLEMENTED | `src/ui/markdown.rs` (`markdown_view_with_base`, `markdown_view`), `src/md_images.rs` (download cache and widgets), re-exported from `src/ui/common.rs`; used by READMEs, issues, pull requests, comments, releases, gists and profile READMEs | `GET /repos/{o}/{r}/readme`; relative links resolve against `https://github.com/{o}/{r}/blob/{ref}/`; images and SVG badges are fetched over public HTTP(S) without a token (GitHub `blob` URLs are converted to `raw.githubusercontent.com`) | `repo` for private | Headings, paragraphs, **bold**, *italic*, ***bold italic***, ~~strikethrough~~, inline code, links, bare URLs, autolinks, fenced code blocks (language label + Copy), ordered/unordered/task lists, block quotes, tables, rules, inline images and block images with link wrapping, SVG badges, HTML subset (`<br>`, `<img>`, `<a href>`, `<summary>`/`<details>`, other tags stripped). Image fetches time out after 20 s, stream down with an 8 MB cap, reject raster images over 8192 px per side or 16 megapixels, retry failed URLs after 20 s, cap the cache at 128 URLs, and show a chip with the reason on failure. HTML `<a href><img></a>` badges are converted to linked Markdown. No full HTML rendering, no KaTeX, no Mermaid; private images that need auth fail with an HTTP error chip | `ui::markdown::tests` (6 tests), `md_images::tests` (4 tests), `graphql::tests::graphql_camel_case_fields_deserialize` |
| File history | IMPLEMENTED | Remote file view history (`GET /repos/{o}/{r}/commits?path=`), local `git log -- path` | REST + local git | `repo` | — | — |
| Raw file access | IMPLEMENTED | `raw_content`, Open Raw / Copy URL | `GET /repos/{o}/{r}/raw/{ref}/{path}` or raw media type | `repo` for private | — | — |
| Create file | IMPLEMENTED | Remote Code tab → `Modal::Prompt` (`NewRemoteFile`) | `PUT /repos/{o}/{r}/contents/{path}` | `repo` | Creates an empty file; edit it afterwards | — |
| Delete file | IMPLEMENTED | File view overlay | `DELETE /repos/{o}/{r}/contents/{path}` | `repo` | — | — |
| Edit file (quick edit) | IMPLEMENTED | File view overlay, `RemoteMsg::SaveRemoteFile` | `PUT /repos/{o}/{r}/contents/{path}` | `repo` | **Single-line edit buffer** in the quick-edit overlay; multi-line edits are lossy there. Use the integrated editor or a local clone for real files | — |
| Upload file | IMPLEMENTED | Remote Code tab upload | `PUT /repos/{o}/{r}/contents/{path}` with chosen file bytes | `repo` | Single file per action | — |

## 5. Commits, history and comparisons (GitHub)

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Commit history | IMPLEMENTED | Remote Commits tab, repo commits list | `GET /repos/{o}/{r}/commits` | `repo` | — | — |
| Commit details and file diffs | IMPLEMENTED | `RemoteCommitDetail` overlay, `commit_files_to_diffs` | `GET /repos/{o}/{r}/commits/{sha}` | `repo` | — | — |
| Compare branches/commits (GitHub) | IMPLEMENTED | `compare`, `remote` | `GET /repos/{o}/{r}/compare/{base}...{head}` | `repo` | Commit comparison on GitHub side is available through the compare API; full UI compare lives in the local Compare screen | — |
| Branch history | IMPLEMENTED | Remote Branches/Commits tabs | `GET /repos/{o}/{r}/commits?sha={branch}` | `repo` | — | — |
| Commit search | IMPLEMENTED | Search screen, Commits category | `GET /search/commits` | `repo` (needs `Accept: application/vnd.github+json`) | Search API | — |
| Blame (GitHub) | BLOCKED (remote) | Local blame via `git blame` in History | Local `git blame`, GitHub REST blame is GraphQL-only (`Blob.blame`) | `repo` for GitHub blame | Patchwork implements blame for local repositories; remote blame is not wired | — |

## 6. Issues

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Global issue list with filters and search | IMPLEMENTED | `src/ui/issues.rs` | `GET /search/issues` (Search API) | `repo` for private | Search API pagination | — |
| Issue detail, create, edit, close, reopen | IMPLEMENTED | `src/ui/issues.rs`, `src/ui/modals.rs` (`Modal::NewIssue`), `src/update/github_a.rs` | `GET/POST/PATCH /repos/{o}/{r}/issues` | `repo` (or `public_repo`) | Title/body edit fields are single-line inputs in the overlay (state stores `String`); multi-line bodies are hard to enter there | — |
| Comments (create, edit, delete) | IMPLEMENTED | Issue overlay | `GET/POST/PATCH/DELETE /repos/{o}/{r}/issues/{n}/comments` | `repo` | Comment composer is single-line (state limitation) | — |
| Labels | IMPLEMENTED | Issue overlay label picker, create/delete label | `GET/POST/DELETE /repos/{o}/{r}/labels`, issue `labels` field | `repo` (push access) | — | — |
| Milestones | IMPLEMENTED | Issue overlay picker, create/update/delete milestone modal | `GET/POST/PATCH/DELETE /repos/{o}/{r}/milestones` | `repo` (push access) | — | — |
| Assignees | IMPLEMENTED | Issue overlay | Issue `assignees` field via `PATCH` | `repo` (triage) | — | — |
| Issue templates | IMPLEMENTED | `load_issue_templates` (`src/update/github_b.rs`), `Modal::NewIssue` | `GET /repos/{o}/{r}/contents/.github/ISSUE_TEMPLATE` | `repo` for private | Templates are read from the repository contents API | — |
| Issue timeline | IMPLEMENTED | Issue overlay | `GET /repos/{o}/{r}/issues/{n}/timeline` | `repo` | — | — |
| Linked pull requests | IMPLEMENTED | Shown via timeline cross-reference events | `Issue.timeline_url` | `repo` | No dedicated linked-PR section beyond timeline events | — |
| Reactions | IMPLEMENTED | Issue overlay/comments | `POST/DELETE /repos/{o}/{r}/issues/{n}/reactions` and comment reactions | `repo` | — | — |

## 7. Pull requests

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Global PR list with filters | IMPLEMENTED | `src/ui/pulls.rs` | `GET /search/issues` (`is:pr`, review-requested/author/assignee filters) | `repo` | Search API | — |
| Create pull request (draft, template, head/base) | IMPLEMENTED | `Modal::NewPull`, `load_pull_template` | `POST /repos/{o}/{r}/pulls` | `repo` | Body is a single-line input | — |
| PR detail: conversation, files, commits, checks | IMPLEMENTED | `src/ui/pulls.rs` | `GET /repos/{o}/{r}/pulls/{n}`, `/files`, `/commits`, `/reviews`, `/comments`, Actions runs | `repo` | — | — |
| File diffs and inline review comments | IMPLEMENTED | Pull overlay Files tab | `GET .../pulls/{n}/files`, `POST .../pulls/{n}/comments` | `repo` | Inline comments can be anchored only to added (`+`) lines, limited to the first 16 added lines listed per file, because state has no arbitrary line selector | — |
| Review threads: list, reply, resolve/unresolve | IMPLEMENTED | `graphql.rs` (`review_threads`, `resolve_review_thread`) | GraphQL review threads + REST replies | `repo` | GraphQL-only thread resolution; reply offered only when a REST `database_id` exists | `review_threads_flatten_graphql_shape` |
| Submit review: comment, approve, request changes | IMPLEMENTED | Pull overlay | `POST .../pulls/{n}/reviews` | `repo` | — | — |
| Merge (merge / squash / rebase), update branch, mergeability | IMPLEMENTED | Pull overlay merge box | `PUT .../pulls/{n}/merge`, `PUT .../pulls/{n}/update-branch` | `repo` (push) | Conflict information comes from GitHub's mergeability flags; no conflict editor for remote merges | — |
| Draft toggle | IMPLEMENTED | Pull overlay | GraphQL `set_pull_request_draft` | `repo` | GraphQL-only | — |
| Close / reopen PR | IMPLEMENTED | Pull overlay | `PATCH /repos/{o}/{r}/pulls/{n}` | `repo` | — | — |

## 8. GitHub Actions

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Workflows list, enable/disable | IMPLEMENTED | `src/ui/actions.rs`, `src/github/rest_actions.rs` | `GET /repos/{o}/{r}/actions/workflows`, `PUT .../enable`, `PUT .../disable` | `repo` | — | — |
| Workflow runs list with filters and pagination | IMPLEMENTED | Actions screen | `GET /repos/{o}/{r}/actions/runs` | `repo` | Polling refresh while runs are active | — |
| Run detail, jobs, steps | IMPLEMENTED | Actions run panel | `GET .../actions/runs/{id}`, `GET .../actions/runs/{id}/jobs` | `repo` | — | — |
| Job logs | IMPLEMENTED | Actions run panel | `GET .../actions/jobs/{id}/logs` (redirect followed, plain text) | `repo` | Log display is clipped at 200,000 characters with a notice | — |
| Cancel, rerun all, rerun failed | IMPLEMENTED | Actions run panel + confirm | `POST .../runs/{id}/cancel`, `/rerun`, `/rerun-failed-jobs` | `repo` | — | — |
| Workflow dispatch | NOT STARTED | Client method exists (`dispatch_workflow`), no UI | `POST .../workflows/{id}/dispatches` | `repo` | Not exposed in the UI | — |

## 9. Releases

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| List releases | IMPLEMENTED | `src/ui/remote.rs` Releases tab | `GET /repos/{o}/{r}/releases` | `repo` for private | — | — |
| Create / edit / delete release | IMPLEMENTED | `Modal::Release`, `PendingAction`s | `POST/PATCH/DELETE /repos/{o}/{r}/releases` | `repo` | — | — |
| Assets: view and download link | IMPLEMENTED | Releases tab | `browser_download_url` opened in the browser | `repo` | — | — |
| Upload / delete release asset | NOT STARTED | Client methods exist (`upload_release_asset`, `delete_release_asset`), no UI wiring | `POST .../releases/{id}/assets`, `DELETE .../assets/{id}` | `repo` | Not exposed in the UI | — |

## 10. Additional GitHub functionality

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Gists | IMPLEMENTED | `src/ui/social.rs`, `src/update/github_b.rs`, `src/ui/modals.rs` (`Modal::Gist`) | `/gists`, `/gists/{id}`, star, comments | `gist` | Editing files deletes removed files by name marker | — |
| Projects (v2) | IMPLEMENTED (read-only) | `graphql.rs` (`repo_projects`), Remote Projects tab | GraphQL `repository.projectsV2` items and field values | `repo` / `read:project` depending on visibility | Read-only; creating or editing project items is not implemented | — |
| Wiki pages | BLOCKED | Only `has_wiki` flag is shown | — | — | **GitHub provides no public REST or GraphQL API to read or edit wiki pages.** Only the separate wiki Git repository (cloning `repo.wiki.git`) could be used, which Patchwork does not do | — |
| Packages | NOT STARTED | REST client methods exist in `src/github/rest_misc.rs` (`user_packages`, `package_versions`, `delete_package_version`); no state, handler or screen | `GET /user/packages`, `GET /users/{u}/packages/{type}/{name}/versions` | `read:packages` | Not surfaced in the UI | — |
| Codespaces | NOT STARTED | REST client methods exist (`codespaces`, `start_codespace`, `stop_codespace`, `delete_codespace`); no state, handler or screen | `/user/codespaces` and start/stop/delete | `codespace` | Not surfaced in the UI | — |
| Webhooks | IMPLEMENTED | Remote Settings tab | `/repos/{o}/{r}/hooks` | `repo` (admin) | — | — |
| Deploy keys | IMPLEMENTED | Remote Settings tab | `/repos/{o}/{r}/keys` | `repo` (admin) | — | — |
| Actions secrets and variables | IMPLEMENTED | Remote Settings tab, `Modal::Secret`, `Modal::Variable` | `/repos/{o}/{r}/actions/secrets`, `/actions/variables` | `repo` (admin) | Secrets sealed locally with `crypto_box`; secret values cannot be read back (GitHub never returns them) | `sealed_box_roundtrip` |
| User profiles, followers, following, follow/unfollow | IMPLEMENTED | `src/ui/social.rs` | `GET /users/{u}`, `/users/{u}/followers`, `/following`, `PUT/DELETE /user/following/{u}` | `user:follow` for follow/unfollow (device flow requests `read:user user:email`; PAT users need `user:follow` scope) | — | — |
| Organizations (browse) | IMPLEMENTED | `src/ui/social.rs` | `GET /user/orgs`, `/orgs/{org}`, `/orgs/{org}/members`, `/orgs/{org}/teams` | `read:org` | — | — |
| Organization management (create/delete teams, membership changes) | NOT STARTED | REST client methods `create_team`/`delete_team` exist in `rest_misc.rs`; no UI | `/orgs/{org}/teams` | `admin:org` | Not surfaced in the UI | — |
| Profile avatars and profile README | IMPLEMENTED | `src/ui/common.rs` (`avatar_img`), `src/app.rs` (`ensure_avatar`, in-memory avatar cache), `src/update/github_b.rs` (`LoadProfile`), `src/ui/social.rs` | Public avatar image URLs downloaded without a token; profile README from `GET /repos/{login}/{login}/readme` (raw fallback) | Public `{login}/{login}` repository for the README | Avatar images are cached per session and fall back to initials while loading or on failure; profile README loads only when the user has a public profile repository. Not exercised against live GitHub | — |

## 11. Notifications, search and activity

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Notifications list, filters, mark read/unread/all, unsubscribe | IMPLEMENTED | `src/ui/notifications.rs`, `src/update/github_b.rs` | `GET /notifications`, `PATCH /notifications`, `PATCH/DELETE /notifications/threads/{id}`, `/subscription` | `notifications` | Repo filter field exists in state but is not exposed in the UI; only client-side polling (GitHub has no notification webhooks for user inboxes) | `notification_subject_number` |
| Windows toast for new unread notifications | IMPLEMENTED | `src/windows.rs` (`notify` via WinRT) + poll diffing with known-unread baseline | Windows toast (AUMID `Patchwork.Patchwork.Desktop`) | n/a | Requires installed Start Menu shortcut for AUMID attribution; not exercised on screen | — |
| Global search: repos, code, issues/PRs, users, commits | IMPLEMENTED | `src/ui/search.rs`, `src/update/github_b.rs` | `/search/repositories`, `/search/code`, `/search/issues`, `/search/users`, `/search/commits` | `repo` for private code/issues; code search needs authentication | Search API rate limits (10 req/min authenticated for code search) | — |
| Developer activity | IMPLEMENTED | `src/ui/activity.rs` | Local commit graph from workspace repos, `GET /users/{login}/received_events`, `GET /search/issues` (assigned, review-requested) | `repo`, `notifications` etc. as above | Local commits come from workspace repositories currently loaded in state | — |
| API rate-limit awareness | TESTING | `src/github/mod.rs` (`RateInfo`, `note_rate`, `current_rate`), status bar in `src/ui/shell.rs` | `X-RateLimit-*` headers | n/a | Display only; no queued retry/backoff UX | — |
| Pagination | TESTING | `Page<T>` + `Link` header parsing (`next_page_from_link`), Load more in screens | REST `Link` headers | n/a | GraphQL cursors used where required | `link_header_next_page` |
| Request caching | VERIFIED (storage) | `src/db.rs` (`http_cache`), ETag conditional GET in `src/github/mod.rs` | SQLite + `If-None-Match` | n/a | Only GET JSON responses; raw bytes and logs bypass cache | `http_cache_roundtrip` |
| Offline / error handling | IMPLEMENTED | `Load<T>` states, `error_box`, toasts, `ApiError::user_message` | n/a | n/a | No explicit offline mode; requests simply fail with messages | `error_messages_are_actionable` |
| Background synchronisation | IMPLEMENTED | 200 ms tick scheduler in `src/update/mod.rs` (notification poll, auto-fetch, active workflow refresh) | REST + local `git fetch` | n/a | Intervals configured in Settings (notification poll ≥ 30 s, auto-fetch 0 disables) | — |

## 12. Local Git (GitHub Desktop scope)

All local Git operations run the real `git` executable (`PATCHWORK_GIT` env var overrides the `git` found in PATH) against real repositories. Core flows are covered by unit tests that create temporary repositories and run actual Git commands. Every Git process is built by `git::git_command()` with Windows' `CREATE_NO_WINDOW` flag and a non-interactive environment, so fetch, pull, push and the other Git operations never open a console window; their output is captured and shown inside Patchwork.

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Clone repository | VERIFIED (core) / IMPLEMENTED (dialog) | `src/git.rs` (`clone`), `Modal::Clone` | `git clone`, HTTPS credential prompt disabled (`GIT_TERMINAL_PROMPT=0`) | n/a | Private repos need credentials configured in Git Credential Manager; not run live | `clone_from_local_path` |
| Add existing local repository / discover | IMPLEMENTED | `git::discover`, `LocalMsg::AddExisting` (native folder picker via `rfd`) | `git rev-parse --show-toplevel` | n/a | — | — |
| Automatic detection of repositories in the clone folder | IMPLEMENTED | `git::repos_in_folder` (root + direct child folders with `.git`, sorted), `db.local_register` (`INSERT OR IGNORE`, `last_opened = 0`), `App::sync_detected_repos` called on startup and when the Local list loads | Local filesystem; clone folder from Settings → Git (default `Documents\GitHub`) | n/a | Only direct children and the folder itself are scanned, not deeper nesting; a detected repository that is removed from the list is added again on the next scan while its folder still exists; detected rows show **found in your clone folder** until opened | `repos_in_folder_detects_git_children_only`, `local_register_keeps_order_and_ignores_duplicates` |
| Local list/home navigation and startup restore | IMPLEMENTED | `LocalMsg::ShowHome` (back button and **All repositories**; sidebar **Local** while a repository is open), `last_local_repo` setting | In-app navigation + SQLite settings | n/a | Startup restores the last opened repository if its folder still exists; otherwise it shows the Local list. Opening a repository still replaces the current one until the user returns to the list | no UI test |
| Initialize repository | IMPLEMENTED | `git::init` test + `Modal` prompt (`PromptAction::InitRepo`) wired in update; the Local screen exposes no Init button (needs a dialog trigger in state) | `git init -b <branch>` | n/a | UI entry point missing; backend + prompt action exist | `init_status_stage_commit_flow` |
| Status, stage, unstage, discard | VERIFIED | `src/git.rs` (`status`, `stage`, `unstage`, `stage_all`, `unstage_all`, `discard_unstaged`, `discard_tracked`, `delete_untracked`), `src/ui/local.rs` | `git status --porcelain=v2 --branch -z --untracked-files=all`, `git add`, `git checkout`, etc. | n/a | Partially staged files appear in both lists; **Stage all** is disabled while Git is busy and refuses conflicted files; Discard resets only unstaged changes | `init_status_stage_commit_flow`, `partially_staged_files_appear_in_both_lists`, `diff_and_discard_changes` |
| Commit and amend | VERIFIED | `git::commit`, Changes tab commit box | `git commit -F - [--amend]` | n/a | — | `init_status_stage_commit_flow`, `stash_tags_and_history` (amend) |
| Diffs (staged, unstaged, commit) | VERIFIED | `git::diff_*`, diff parser, Changes tab / diff viewer | `git diff --no-color` variants | n/a | — | `unified_diff_parser_handles_edge_cases`, `diff_and_discard_changes` |
| Branches: create, switch, rename, delete, publish, merge | VERIFIED (create/switch/rename/delete/merge) / IMPLEMENTED (publish, switch remote) | `src/git.rs`, `src/ui/local.rs`, `Modal::Branch` | `git switch`, `git branch -m/-d/-D`, `git merge`, `git push -u` | n/a | Remote-tracking branches can be merged but not checked out directly (the UI only offers Switch for local branches) | `branches_merge_conflict_and_resolution` |
| Merge conflicts and resolution | VERIFIED | `src/git.rs` (`unmerged_files`, `resolve_conflict`, `continue_merge`), `src/ui/local.rs` | `git merge`, `git add`, `git commit`, `git merge --abort` | n/a | Conflict resolution in UI is whole-file ours/theirs/mark-resolved; no in-app 3-way hunk editor | `branches_merge_conflict_and_resolution` |
| Abort / continue merge, rebase | IMPLEMENTED | `src/ui/local.rs` banner actions | `git merge --abort`, `git rebase --continue/--abort`, `git cherry-pick/revert --continue` | n/a | Rebase abort/continue and cherry-pick/revert continue wired in `git.rs`; abort for merge exercised in tests, others not | — |
| Fetch, pull (merge/rebase/ff-only), push, force push with lease, publish | IMPLEMENTED | `src/update/local.rs`, `src/ui/local.rs`; hidden process start in `git::git_command()` (`CREATE_NO_WINDOW`) | `git fetch --prune`, `git pull --no-edit [--rebase|--ff-only]`, `git push`, `git push --force-with-lease` | Git credentials | Prompt-based auth disabled; uses Git's configured credential helper; commands run hidden and report results inside the app (no console window) | — |
| Stashes | VERIFIED | `git::stash_*`, Local Stashes tab | `git stash push/list/pop/apply/drop`, `git stash show -p` | n/a | — | `stash_tags_and_history` |
| Tags | VERIFIED | `git::create_tag/delete_tag`, Local Tags tab | `git tag`, `git push --tags` | n/a | — | `stash_tags_and_history` |
| Remotes | VERIFIED | `git::remotes/add_remote/remove_remote/rename_remote/set_remote_url` | `git remote` | n/a | Adding a remote from the UI has no trigger (prompt action exists in update, no dialog opener in state) | `remotes_and_identity` |
| Git identity (per repo) | VERIFIED | `git::identity`, `config_set`, Local Identity tab | `git config --local user.name/user.email` | n/a | Global identity settings fields exist in Settings but are not populated from `git config --global`; use the Local Identity tab | `remotes_and_identity` |
| Open in Explorer / external editor / terminal | IMPLEMENTED | `util::reveal_in_explorer`, `windows::open_in_editor`, terminal `NewInCwd` | `explorer /select,`, configured editor command, ConPTY | n/a | External editor setting accepts a single command token | — |
| Open repository on GitHub / in browser | IMPLEMENTED | `util::open_url` | Default browser | n/a | — | — |

## 13. Developer features beyond GitHub.com / GitHub Desktop

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Unified workspaces | IMPLEMENTED | `src/ui/workspace.rs`, `src/update/local.rs` (WorkspaceMsg), `src/db.rs` (`workspaces`, `workspace_repos`, `workspace_settings`) | SQLite + local Git status per repo | n/a | The "Restore workspace on startup" toggle is saved, but startup always restores the last active workspace regardless of the toggle | `workspaces_and_repos` |
| Workspace-specific settings | IMPLEMENTED | Shell override and editor override per workspace (`workspace_settings` table) | SQLite | n/a | Shell override is consumed by `TerminalManager::workspace_shell`; editor override is stored in workspace settings and used for Open in Editor | — |
| Integrated terminal | VERIFIED (session + VT100 parse) / IMPLEMENTED (UI) | `src/terminal.rs` (`portable-pty` ConPTY, `vt100`, query replies for DSR/DA/OSC), `src/ui/terminal.rs`, `src/update/editor.rs` | Real ConPTY session running `cmd.exe`, `powershell.exe`, `pwsh.exe` or Git Bash; keyboard input encoded to VT sequences | n/a | Scrollback buffer exists in the parser API but there are no scroll controls/key bindings; `terminal_font_size` setting is saved but the canvas renders with a fixed monospace size; bold/italic attributes are not rendered | `pty_session_runs_real_command_and_parses_output`, `encode_common_keys`, `shell_resolution_prefers_override_then_setting` |
| Multiple terminal sessions, shell picker | IMPLEMENTED | `TerminalManager`, shell tabs in `src/ui/terminal.rs` | `available_shells()` detects installed shells | n/a | — | — |
| Command palette | IMPLEMENTED | `src/ui/palette.rs`, `palette_entries` in `src/app.rs`, `update_palette` in `src/update/mod.rs` | Local navigation/commands, fuzzy filter | n/a | Search box has a stable id but is not auto-focused on open (click it or press keys after opening); selection beyond the visible list is not auto-scrolled | `fuzzy_match_handles_subsequences_and_misses` |
| Interactive commit graph | IMPLEMENTED | `src/ui/history.rs`, `layout_graph` in `src/update/local.rs` | `git log --graph`-style data parsed from `git log` with parents; lanes drawn client-side | n/a | Lanes capped at 10; graph is rendered with text glyphs, not a canvas | — |
| Repository comparison | IMPLEMENTED | `src/ui/compare.rs`, `src/update/local.rs` (CompareMsg) | `git rev-list`, `git diff --numstat`, `git diff` between refs | n/a | Compares branches/refs within a local repository; repository-to-repository comparison is not implemented | — |
| Integrated editor | IMPLEMENTED | `src/ui/editor.rs`, `src/update/editor.rs` | Local filesystem + `PUT /repos/{o}/{r}/contents/{path}` for remote files | `repo` | Editable text area is plain text; syntax highlighting is shown in a read-only preview pane (capped at 600 lines / 200 KB). `editor_tab_size`, `editor_word_wrap`, `editor_show_line_numbers` are saved but not consumed by the text area. Remote files saved from local editor use a fixed commit message; quick-edit in the repo view is single-line | — |
| Find / replace in editor | IMPLEMENTED | `src/ui/editor.rs`, `EditorMsg` handlers | Local editor content | n/a | — | — |
| Unsaved-change tracking | IMPLEMENTED | `EditorFile::is_dirty`, close confirmation (`PendingAction::CloseEditorFile`) | Local state | n/a | — | — |
| Port manager and cloudflared tunnels | IMPLEMENTED (live listeners and one managed job verified on screen) | `src/ports.rs`, `src/update/ports.rs`, `src/ui/ports.rs`, `PortsMsg` in `src/state.rs`, tick rescan in `src/update/mod.rs` | `netstat -ano -p tcp` + `tasklist /FO CSV /NH` for listeners; jobs run `cmd.exe /D /S /C <command>` in the folder chosen with **Change folder…** on the Ports screen (native folder picker, works with no repository open), otherwise the open local repository or first workspace repository; `taskkill /PID <pid> /T /F` stops process trees; quick tunnels run `cloudflared tunnel --no-autoupdate --url http://127.0.0.1:<port>` and parse the public `https://*.trycloudflare.com` URL from its log | n/a locally; cloudflared talks to Cloudflare | Windows only; `cloudflared.exe` must be installed (PATH, default folders or a saved custom path); quick tunnels are temporary; pre-existing services on a port are never claimed by a job, a job stops waiting for a port after 60 s, sharing a port needs a confirmation click, listeners are only scanned while the Ports screen is open, and closing Patchwork stops all managed processes and tunnels. The Open ports list hides app and Windows service ports by default (**Developer ports** shows dev tools plus managed job/tunnel ports; **All ports** shows everything with Dev/App/System badges). In an earlier debug session the screen showed 28 real listeners and cloudflared was found at its default install path (Share and Start quick tunnel enabled); the `python -m http.server 8000` preset started, was matched to `:8000`, streamed output into the expanded panel and **Stop** closed the port. Starting a Cloudflare tunnel was not exercised | `ports::tests` (8 tests: command port parsing, netstat/tasklist parsing, tunnel URL extraction, listener matching, pre-existing port not claimed, process classification, managed ports always shown, default filter hides app/service ports) |

## 14. Customisation

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Themes (Patchwork Dark, Midnight, Graphite, Patchwork Light, Follow Windows) | VERIFIED (selection logic) / IMPLEMENTED (UI) | `src/config.rs` (`ThemeChoice`), `src/theme.rs`, `src/ui/settings.rs` | Local settings; system theme read from `AppsUseLightTheme` | n/a | — | `default_palette_matches_brand`, `light_theme_is_selected_by_choice_and_system_flag`, `system_theme_reads_without_panicking` |
| Accent colours (Mint, Sky, Violet, Amber, Rose) | IMPLEMENTED | `AccentChoice`, `accent_for` in `src/theme.rs` | Local settings | n/a | — | Palette defaults covered by `default_palette_matches_brand` |
| Layout / sidebar visibility and width | IMPLEMENTED | Sidebar toggle, Settings width stepper | Local settings | n/a | — | `settings_roundtrip_preserves_shortcuts` (clamping) |
| Editor preferences | IN PROGRESS | Settings UI + handlers save font size, tab size, word wrap, line numbers | Local settings | n/a | Font size is applied in the editor; tab size, word wrap and line-number toggles are saved but not honoured by the editable text area/preview | — |
| Terminal preferences | IN PROGRESS | Shell picker + terminal font size saved | Local settings | n/a | Default shell is applied to new sessions; font size is saved but not applied by the terminal renderer | — |
| Git preferences | IMPLEMENTED | Default branch, pull strategy, merge method, confirm-discard, clone folder, external editor | Local settings; `git` commands | n/a | Global identity fields in Settings are placeholders that are never populated; per-repo identity works in Local → Identity | — |
| Notification preferences | IMPLEMENTED | Enable toasts, poll interval, auto-fetch interval | Local settings; tick scheduler | n/a | — | — |
| Behaviour preferences | IN PROGRESS | Restore route (honoured), restore workspace toggle (saved, see workspaces limitation) | Local settings | n/a | See workspaces | — |
| Keyboard shortcuts | IMPLEMENTED | `Settings.shortcuts`, `Binding::parse`, capture UI in Settings → Shortcuts | Local settings | n/a | Only bindings containing Ctrl or Alt are matched as global shortcuts | `binding_parses_modifiers_and_key`, `settings_roundtrip_preserves_shortcuts` |
| Updates | IMPLEMENTED (offline helper logic tested; live install not run) | `src/update/github_b.rs` (`check_updates_task`, `download_update_task`, `install_downloaded_update`), `src/update/self_update.rs`, `src/ui/settings.rs`, `src/update/misc.rs` (`InstallUpdate`) | GitHub Releases API on `settings.update_repo` (`owner/repo`); picks `*-setup.exe`, then `.exe`, then `.msi` asset; downloads to `%LOCALAPPDATA%\Patchwork\updates`, then a hidden PowerShell helper (UTF-8 with BOM, exclusive lock file) waits for Patchwork to exit, runs the installer silently (`/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS` or `msiexec /qn /norestart`), chooses the install folder whose `DisplayVersion` matches the release, restarts the installed exe and logs start, errors and exit code to `last-update.log` | none for public repo | Manual check only (no scheduled auto-check). Settings asks for confirmation, then downloads and applies the update automatically and Patchwork exits and restarts; if the installer fails, Patchwork still tries to restart the previous version and the error or exit code is in `last-update.log`; startup cleanup skips the updates folder while the helper lock is held. The live in-place install/restart flow was not executed during this session | `update::self_update::tests` (6 tests, including PowerShell 5.1 syntax parse and helper lock cleanup), `cargo check` passes |
| Cache management | IMPLEMENTED | Settings → About shows data dir, DB path, cache count; Clear cache | SQLite `http_cache` | n/a | — | `http_cache_roundtrip` |

## 15. Windows integration

| Feature | Status | Implementation | Integration | Permissions | Limitations | Test results |
|---|---|---|---|---|---|---|
| Native Windows title bar and standard window controls | IMPLEMENTED | `decorations: true` in `src/app.rs`; in-app header (brand mark, back, search, Commands, bell, account chip) in `src/ui/shell.rs` | iced/winit native window decorations; Windows provides minimise, maximise/restore and close | n/a | Title bar and in-app header viewed on screen in a debug session | — |
| Single instance + argument hand-off | IMPLEMENTED | `src/main.rs`, `windows::acquire_single_instance`, `forward_to_running_instance`, `take_inbox_messages` | `CreateMutexW("Local\\Patchwork.SingleInstance.Mutex")`, inbox file `%LOCALAPPDATA%\Patchwork\deeplink.txt` | n/a | — | — |
| `patchwork://` protocol registration and deep links | VERIFIED (parsing) / IMPLEMENTED (registration + routing) | `windows::register_protocol_handler`, `parse_deep_link`, `App::handle_deep_link` | HKCU `Software\Classes\patchwork` | n/a | Registration happens at startup; install-time registration is in the installer script | `deep_link_parsing`, `deep_link_from_process_args` |
| AppUserModelID | IMPLEMENTED | `windows::set_app_user_model_id`, `APP_USER_MODEL_ID = "Patchwork.Patchwork.Desktop"`, `register_protocol_handler` writes `DisplayName` and `IconResource` | `SetCurrentProcessExplicitAppUserModelID`, HKCU AppUserModelId registration | n/a | Toast attribution and taskbar grouping need the installed Start Menu shortcut | — |
| Windows notifications (toasts) | IMPLEMENTED | `windows::notify` via `tauri-winrt-notification` | WinRT toast | n/a | Not observed on screen during this session | — |
| Native file dialogs | IMPLEMENTED | `rfd` folder/file pickers (add repo, clone destination, open file, upload file) | Windows common dialogs | n/a | — | — |
| Secure credential storage | IMPLEMENTED | `keyring` (`windows-native`) | Windows Credential Manager | n/a | — | — |
| System theme awareness | TESTING | `windows::system_prefers_dark` reads `AppsUseLightTheme`; polled on tick | Registry `HKCU\...\Themes\Personalize` | n/a | Only the read call was unit-tested | `system_theme_reads_without_panicking` |
| Taskbar / window icon and in-app brand mark | IMPLEMENTED | `examples/mkicon.rs` generates `assets/logo-mark.png`, `assets/icon-256.png` and `assets/icon.ico` (7 sizes) from `assets/brandmark/pwblacklogo.png`; `App::load_window_icon` decodes `assets/icon-256.png`; `windows::apply_window_icon` sets `WM_SETICON` `ICON_BIG` and `ICON_SMALL` on the app window from the embedded ICO (with `icon.ico` fallback); AUMID registration writes `DisplayName` and `IconResource`; installer shortcuts and `UninstallDisplayIcon` use `{app}\icon.ico`; header, login and About screens embed `assets/logo-mark.png` | Iced window icon (`window::icon::from_rgba`), Win32 `WM_SETICON`, AUMID registry | n/a | `icon-256.png` was inspected as an image; the v0.1.3 taskbar icon fix was not viewed on screen | `apply_window_icon` is called on window id and every tick; no unit test |
| File system / Explorer integration | IMPLEMENTED | `util::reveal_in_explorer`, `windows::open_in_editor` | `explorer /select,`, `ShellExecuteW`/command | n/a | — | — |
| Auto-updates | IMPLEMENTED (offline helper logic tested; live install not run) | See Updates above | GitHub Releases API + hidden PowerShell helper installs in place and restarts Patchwork | n/a | Manual check; no scheduled auto-check; helper waits up to 30 s for the old process to exit; install failure is reported only in `last-update.log` | `update::self_update::tests` (6 tests) |
| UI polish pass and motion | IMPLEMENTED | Focus and hover borders on text inputs (`style::text_input_focus`), animated loading dots (`common::set_tick`), clickable Markdown links, clickable image cards, Ports screen; subtle motion in `src/anim.rs`: modal and command palette backdrop fade + panel slide on open/close (closing snapshots), short route fade, toast rise, expanded output-panel fade; 30 fps tick only while moving | n/a | n/a | Settings (Appearance), Ports & tunnels, Repositories, Local changes, History, command palette and a modal were viewed on screen; palette/modal closing snapshots cleared after close and the expanded output panel rendered live job output. Mid-animation frames were not captured, and other screens were not reviewed | `anim::tests` (2), `cargo check` passes |

## 16. Packaging, documentation and tests

| Item | Status | Details |
|---|---|---|
| Unit tests | VERIFIED | 70 tests, 0 failures (`cargo test --lib` on 2027-01-01). See [TESTING.md](TESTING.md). |
| Live end-to-end GitHub tests | IN PROGRESS | Read-only live data verified in a signed-in debug session (account avatar, repository list, rate-limit counts). Write actions and the remaining GitHub flows are untested; see the manual checklist in [TESTING.md](TESTING.md). |
| Visual UI review | IN PROGRESS | Viewed on screen: Settings (Appearance), Ports & tunnels, Repositories, Local changes, History, command palette, New repository modal, header and sidebar. Other screens were not reviewed. |
| Build and packaging docs | IMPLEMENTED | [BUILD.md](BUILD.md), `installer/patchwork.iss`, `scripts/package.ps1`, `scripts/make-icon.ps1`, `scripts/release.ps1` (see BUILD.md for the exact files present). |
| Automated release script | VERIFIED live (v0.1.2; plus 189 local/mocked assertions) | `scripts/release.ps1` (Windows PowerShell 5.1): requires a clean tree on `main`, checks `origin`, picks the next version from the latest `v*` tag and `Cargo.toml`, updates `Cargo.toml`/`Cargo.lock` when the version changes (otherwise tags the current `HEAD` without a version commit), runs `cargo test --lib` and `scripts/package.ps1`, commits `Release vX.Y.Z` when needed, tags it, pushes `main` and the tag, then creates the GitHub release as a draft, uploads the installer and publishes it as latest with notes grouped from commit subjects (`feat:`, `fix:`, other), an Installer section (SHA-256, size) and the installer asset. Existing releases or drafts with the tag are updated and an asset with the same name is replaced. Options: `-DryRun`, `-Version`, `-Bump`, `-SkipTests`, `-Resume`. Token from `GITHUB_TOKEN`, `GH_TOKEN` or the Git credential helper (looked up non-interactively). Checked with 189 assertions (78 helper, 77 end-to-end, 34 version edge-case) in temporary repositories against a local bare remote and a mock API; `-DryRun` previewed `v0.1.1` and `v0.1.2`. The live run on 2027-01-01 published `v0.1.2` from commit `97fe224` (version commit `f9341c7`, installer `dist\Patchwork-Setup-0.1.2.exe`, 10,655,778 bytes) and uploaded the asset to https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.2 |
| Installer script (Inno Setup 6) | VERIFIED (compiled and silently installed/uninstalled in a temp folder) | `installer/patchwork.iss`: installs `patchwork.exe`, LICENSE, README and icon, Start Menu and optional desktop shortcuts carrying the AUMID, registers `patchwork://` under `HKCU`, bundles `assets/icon.ico`. Compiled with Inno Setup 6.7.3 via `scripts/package.ps1` into `dist/Patchwork-Setup-0.1.0.exe`, `0.1.1`, `0.1.2` and `dist/Patchwork-Setup-0.1.3.exe`; v0.1.3 shortcuts and uninstaller icon use `{app}\icon.ico` and the AUMID registry entry includes `IconResource`; the interactive wizard and Start Menu/desktop shortcuts were not clicked through |
| User guide, architecture, API notes | IMPLEMENTED | [USER_GUIDE.md](USER_GUIDE.md), [ARCHITECTURE.md](ARCHITECTURE.md), [GITHUB_API.md](GITHUB_API.md) |
| Licence | VERIFIED | GNU AGPL-3.0 (`LICENSE`, `Cargo.toml` `AGPL-3.0-or-later`). |
| Landing page (`index.html`) | VERIFIED (render and installer lookup in Chromium) | Repository-root `index.html`: minimal black page with only the big Patchwork brandmark (`assets/brandmark/pwblack.png`), a **Download** button and a **Source** button. Download resolves the latest GitHub release of `Plutonium-Workshop/patchwork` through the API, prefers the `*-setup.exe` asset, and falls back to the releases page. Viewed in Chromium at 1281×720 (desktop layout and screenshot) and measured at 390×780 (no overflow, buttons on one row) with no console errors; the resolved link was read from the page and the file download itself was not clicked through |

---

## Genuine API and platform limitations

These are real constraints of GitHub's platform or of this codebase; they are not workarounds that were skipped silently.

1. **Trending has no official API.** Patchwork approximates it with the Search API (recently created repositories sorted by stars) and shows it in the Dashboard as trending.
2. **Wiki pages have no public REST or GraphQL API.** Editing wiki pages is BLOCKED; only `has_wiki` is displayed.
3. **GraphQL-only features.** Pinned repositories, contribution calendar, Projects v2, review-thread resolution, PR draft toggling (GraphQL mutation) and the GraphQL rate-limit info use GitHub's GraphQL API; all other data uses REST.
4. **No notification webhooks for user inboxes.** Notifications are refreshed by client-side polling (default 60 s). Windows toasts are raised when the poll finds new unread IDs.
5. **OAuth App tokens do not expire and have no refresh token.** Patchwork implements the Device Flow (user-supplied client ID, no client secret). Token refresh is BLOCKED for OAuth Apps.
6. **Package registry browsing and Codespaces are NOT STARTED in the UI.** REST client methods exist in `src/github/rest_misc.rs`, but there is no screen or message flow.
7. **Repository-scoped GitHub actions that require a PAT scope not requested by the Device Flow** (for example `delete_repo` on a classic PAT or `user:follow`) depend on the scopes the user granted. Errors from GitHub are shown verbatim through `ApiError::user_message`.
8. **Markdown rendering covers most GitHub README syntax but is not a browser engine** (see Section 4). Markdown images and SVG badges are downloaded over public HTTP(S) only (no GitHub token, 8 MB streamed cap, 20 s timeout, raster images limited to 8192 px per side and 16 megapixels), so private images that require authentication fail and show an error chip; failed URLs retry after 20 s, and the in-memory cache is capped at 128 URLs. Inline images do not float around text and long paragraphs with inline images may clip at the window edge. Raw HTML is limited to `<br>`, `<img>`, `<a href>`, `<summary>`/`<details>` and stripped other tags; there is no KaTeX or Mermaid rendering, and GitHub-specific embeds (videos, gists, issue references) are not expanded.
9. **Several GitHub text-entry forms are single-line** because the underlying state stores `String` (issue/PR/release bodies, comments, prompt values) and the repository quick-edit buffer is single-line, which is lossy for multi-line files. Use the integrated editor for local/remote file editing.
10. **Inline PR review comments** can only be anchored to added (`+`) lines among the first 16 listed added lines per file.
11. **Terminal:** real ConPTY sessions with VT100 parsing and query replies; no scrollback UI controls, no per-cell bold/italic styling, and the saved terminal font size is not applied to the canvas.
12. **Updater:** downloads the release package, then a hidden PowerShell helper installs it in place and restarts Patchwork; there is no automatic background check, and the live in-place install flow was not run in this session.
13. **Local-only gaps:** UI triggers for "Initialize repository" and "Add remote" are absent from the Local screen although `update/misc.rs` implements the prompt actions (`PromptAction::InitRepo`, `PromptAction::NewRemote`, `PromptAction::NewTag`); creating a tag from the Local UI also has no opener. Remote-tracking branches can be merged but not checked out directly. Abort/continue for rebase/cherry-pick/revert exist in the Git wrapper and Local banner actions but only merge conflict flow was exercised by tests.
14. **Settings not yet honoured:** `restore_workspace` toggle, `editor_tab_size`, `editor_word_wrap`, `editor_show_line_numbers`, `terminal_font_size`, and the global `git_identity_name`/`git_identity_email` fields are persisted but not consumed.
15. **Global shortcut handling** requires Ctrl or Alt in the binding; plain-key bindings are ignored as global shortcuts (text entry keeps plain keys).
16. **Command palette** search input is not auto-focused on open; the first click or keystroke goes to the field only after focusing it.
17. **Port manager is Windows-only.** Listener scanning uses `netstat`/`tasklist` and process stop uses `taskkill`; quick tunnels need a local `cloudflared.exe`. Quick tunnel URLs are temporary and not guaranteed to stay reachable.
18. **Profile avatars and profile READMEs are only shown for data the API returns publicly.** Private profile repositories and authenticated avatar variants need a token with access; a profile README is only loaded when a public `{login}/{login}` repository exists.
19. **Live GitHub verification is partial.** Read-only data loaded in a signed-in session (account avatar, repository list, rate-limit counts). Write actions and most other REST/GraphQL flows are implemented against the documented endpoints but were not executed against a real GitHub account in this environment.
