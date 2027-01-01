# Testing Patchwork

Patchwork is tested at three levels: automated unit tests, build checks, and manual
end-to-end verification against a real GitHub account. This page says what each level
covers today and what is still unverified.

## Automated tests

```sh
# Git Bash on Windows, with the GNU toolchain's C compiler on PATH (see docs/BUILD.md)
export PATH="$HOME/.cargo/bin:/path/to/w64devkit/bin:$PATH"
cargo test
```

```powershell
# PowerShell
$env:Path = "$env:USERPROFILE\.cargo\bin;<path-to-w64devkit-bin>;$env:Path"
cargo test
```

The unit tests need no GitHub account or network access. They create temporary Git
repositories, temporary SQLite databases (on disk and in memory), real ConPTY sessions
and small helper inputs, and clean up after themselves.

### What the tests cover

72 unit tests are defined in the source. All 72 pass in the latest run on 2027-01-01
(42 original tests plus eight port-manager tests, six Markdown renderer tests, four
Markdown image loader tests, one GraphQL camelCase test, two animation helper tests, seven
self-update helper tests, one local repository database test and one clone-folder scan
test, listed below).

| Module | Tests | What they verify |
|---|---|---|
| `src/auth/mod.rs` | `secret_debug_is_redacted`, `token_response_error_mapping` | Secrets never appear in `Debug` output; OAuth token error responses map to readable messages |
| `src/config.rs` | `binding_parses_modifiers_and_key`, `settings_roundtrip_preserves_shortcuts` | Shortcut strings parse into modifiers + key; settings survive a JSON round trip with shortcuts |
| `src/db.rs` | `settings_and_accounts_roundtrip`, `http_cache_roundtrip`, `workspaces_and_repos`, `recent_repos_are_ordered_by_visit`, `local_register_keeps_order_and_ignores_duplicates`, `alerts_and_local_repos` | SQLite schema and queries: settings, accounts, HTTP cache with TTL, workspaces and their repositories, recent visits, alert baselines, local repository list, and registering detected repositories without duplicates or order changes |
| `src/git.rs` | `init_status_stage_commit_flow`, `partially_staged_files_appear_in_both_lists`, `diff_and_discard_changes`, `branches_merge_conflict_and_resolution`, `stash_tags_and_history`, `remotes_and_identity`, `clone_from_local_path`, `repos_in_folder_detects_git_children_only`, `unified_diff_parser_handles_edge_cases` | Real `git` CLI operations in temp repositories: init, status (porcelain v2), stage/unstage, commit, diff, discard, partially staged files shown in both lists with discard keeping staged changes, branch and merge with conflict resolution, stash, tags, remotes, identity, clone, clone-folder scanning (only child folders with `.git`, sorted), and diff parsing |
| `src/github/mod.rs` | `link_header_next_page`, `url_building_and_encoding`, `error_messages_are_actionable`, `custom_accept_replaces_default_json_accept` | Pagination header parsing, request URL construction/encoding, actionable error text for HTTP failures, and exactly one `Accept` header when a custom media type is requested (fixes release installer downloads) |
| `src/github/graphql.rs` | `graphql_camel_case_fields_deserialize` | GraphQL pinned and contribution responses deserialize camelCase fields (`nameWithOwner`, `totalContributions`, `contributionCount`, `contributionDays`, `stargazerCount`, …) into their structs |
| `src/github/sealed_box.rs` | `sealed_box_roundtrip`, `sealed_box_rejects_bad_key` | libsodium sealed-box encryption used for repository secrets/variables round-trips and rejects malformed keys |
| `src/github/types.rs` | `issue_repo_name_from_urls`, `content_decoding_ignores_newlines`, `event_summaries`, `notification_subject_number`, `review_threads_flatten_graphql_shape` | GitHub JSON model helpers: URL parsing, base64 content with embedded newlines, event summaries, notification URLs, GraphQL review-thread flattening |
| `src/anim.rs` (new) | `easing_is_clamped_and_monotonic`, `closing_snapshots_are_pruned_after_the_animation` | Animation timing: ease-out curve clamped to 0..=1, open/close progress bounds, and cleanup of finished closing snapshots |
| `src/ports.rs` (new) | `expected_ports_are_parsed_from_common_commands`, `netstat_and_tasklist_are_parsed`, `tunnel_urls_are_extracted_from_logs`, `listener_assignment_tracks_new_ports`, `preexisting_expected_port_is_not_claimed`, `processes_are_classified_for_the_port_filter`, `managed_ports_are_always_developer_ports`, `default_port_filter_hides_app_and_service_ports` | Port manager parsing: ports inferred from dev commands (`http.server 8000`, `--port`, `PORT=`), `netstat`/`tasklist` parsing, cloudflared quick-tunnel URL extraction, matching newly opened listeners to waiting jobs, refusing to claim pre-existing ports for a new job, classifying processes as developer/application/system for the port filter, always showing ports owned by managed jobs, and hiding app/service ports by default |
| `src/update/self_update.rs` (new) | `helper_script_waits_and_runs_installer_silently`, `helper_script_parses_in_windows_powershell`, `update_file_name_is_sanitized`, `cleanup_removes_old_update_artifacts_and_keeps_log`, `cleanup_skips_update_files_while_helper_holds_lock`, `installer_signature_is_checked`, `launch_update_rejects_missing_installer` | In-place update helper: generated PowerShell (UTF-8 with BOM, non-ASCII paths) waits for the current PID, runs the installer silently, logs errors, shows a failure dialog when installation fails, chooses the install folder matching the new version, restarts Patchwork and cleans up; the script parses with Windows PowerShell 5.1; asset file names are sanitized; stale update files are removed while `last-update.log` is kept; startup cleanup skips files while the helper holds its lock; EXE and MSI installer headers are validated before closing the app; missing installer paths are rejected |
| `src/md_images.rs` | `svg_sizes_come_from_attributes_or_view_box`, `svg_badges_decode_as_svg`, `raster_images_decode_with_natural_size`, `unsupported_addresses_fail_without_network` | Markdown image loader: SVG width/height or viewBox parsing, SVG badge decoding and display size, raster decode with natural size and aspect-ratio scaling, rejection of invalid/non-image data, and local validation of unsupported addresses without network |
| `src/ui/markdown.rs` | `inline_parser_emits_formatted_spans`, `links_and_images_parse`, `lists_and_tables_are_detected`, `relative_urls_resolve_against_base`, `headings_require_a_space_and_badges_render_as_links`, `html_linked_badges_convert_to_linked_markdown` | Markdown renderer: inline emphasis, inline code and link spans, link/image/linked-image parsing, list and table detection, relative URL resolution (including GitHub blob→raw image URLs), heading detection, inline image discovery with surrounding text, linked-badge labels without `[image: …]` placeholders, and HTML `<a><img></a>` badge conversion to linked Markdown |
| `src/syntax.rs` | `rust_code_is_highlighted_with_multiple_colors`, `unknown_extension_falls_back_to_plain_text`, `highlighter_tracks_multiline_state` | Syntax highlighting via syntect for known extensions, plain-text fallback, multi-line state |
| `src/terminal.rs` | `encode_common_keys`, `shell_resolution_prefers_override_then_setting`, `pty_session_runs_real_command_and_parses_output` | Key encoding for the PTY, shell resolution order, and a real ConPTY `cmd.exe` session whose output appears in the VT100 screen |
| `src/theme.rs` | `default_palette_matches_brand`, `light_theme_is_selected_by_choice_and_system_flag` | Brand palette values from the logo; theme choice and system light/dark resolution |
| `src/util.rs` | `fuzzy_match_handles_subsequences_and_misses`, `relative_time_units`, `number_formatting` | Command palette fuzzy matching, relative timestamps, number formatting |
| `src/windows.rs` | `deep_link_parsing`, `deep_link_from_process_args`, `system_theme_reads_without_panicking` | `patchwork://` deep-link parsing (repo, issue, pull request, clone URL, settings, focus), argument extraction, theme query |

Not covered by unit tests: live GitHub API calls, UI rendering, the installer build, and
the live update download and in-place install flow (see the checklist below).

### Icon assets

`assets/logo-mark.png`, `assets/icon-256.png` and `assets/icon.ico` are generated from
`assets/brandmark/pwblacklogo.png` by `examples/mkicon.rs`:

```sh
cargo run --quiet --example mkicon
# or: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\make-icon.ps1
```

## What was verified manually in this session

- `cargo build` succeeds and produces `target\debug\patchwork.exe`.
- The v0.1.4 release script ran on 2027-01-01: all 72 unit tests passed, it built `dist\Patchwork-Setup-0.1.4.exe` (10,815,567 bytes, SHA-256 `b0bb01a51bebf161c8da31319f081b061cbdc560e434d915a49a71fb7e69adce`), pushed commit `093981d` and tag `v0.1.4`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.4 with the installer asset.
- Live update download probe on 2027-01-01: the real `GitHub::download_release_asset` code path (API asset URL, token, `Accept: application/octet-stream`, cross-host redirect) downloaded the v0.1.3 asset: 10,801,784 bytes starting with `MZ` (a valid PE installer). The full helper-driven install and restart over an installed app was not run.
- The v0.1.3 release script ran on 2027-01-01: all 70 unit tests passed, it built `dist\Patchwork-Setup-0.1.3.exe` (10,801,784 bytes, SHA-256 `6a7f71037b27d78336ac94c425d07536236b83703cdc0f9039fd337f6e993049`), pushed commit `6cc7f03` and tag `v0.1.3`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.3 with the installer asset.
- `cargo test --lib` passed 72 of 72 unit tests on 2027-01-01 (42 original tests plus 8 port-manager tests, 6 Markdown renderer tests, 4 Markdown image loader tests, 1 GraphQL camelCase test, 2 animation helper tests, 7 self-update helper tests, 1 local repository database test and 1 clone-folder scan test).
- The v0.1.3 changes compile and pass their tests, but the pinned cards, non-ASCII shaping, profile error states, downloaded Markdown images/SVG badges, runtime taskbar icon, clone-folder detection and Local list navigation were not viewed on screen in this session; the taskbar icon was not checked on screen or on a taskbar.
- `scripts/make-icon.ps1` ran and regenerated `assets/logo-mark.png`, `assets/icon-256.png` and `assets/icon.ico` from `examples/mkicon.rs`.
- `index.html` was opened in Chromium at 1281×720: the big brandmark loaded, only **Download** and **Source** were visible, the page had no overflow and no console errors, and **Download** resolved to the latest release installer (`Patchwork-Setup-0.1.0.exe`). At a 390×780 viewport the brandmark was 343 px wide, both buttons were centered on one row and the page did not overflow; the download itself was not clicked through.
- Every Git command now starts through `git::git_command()` with `CREATE_NO_WINDOW` on Windows (and the non-interactive environment), so fetch, pull, push and other Git operations do not open a console window. All unit tests run real Git operations through it and pass. A GUI-subsystem test binary calling `Git::fetch` on this repository completed successfully while a window watcher (25 ms poll for 15 s) saw no console window. The release binary was rebuilt with the change; the full app was not restarted for a live check because an earlier instance was still open.
- The debug executable was launched with a saved signed-in account and inspected on
  screen. The Repositories screen loaded live GitHub data (repository list, rate-limit
  counts, account avatar), and Settings (Appearance), Ports & tunnels (28 real TCP
  listeners), the command palette and the New repository modal were viewed.
- Opening Ports & tunnels no longer crashes: the screen rendered its listeners, managed
  processes and cloudflared sections without a panic and `stderr` stayed empty.
- Command palette and modal open/close transitions were exercised (open, Escape/X close);
  the closing snapshot cleared afterwards, which confirms the 30 fps animation tick
  attaches and prunes. Individual mid-animation frames were not captured.
- With this repository opened in Local changes, History rendered both split panes and
  Ports & tunnels ran `python -m http.server 8000`: the job showed `Running` + `:8000`, its
  output panel showed the captured request log, **Hide output** / **Output** toggled the
  panel, and **Stop** ended the process and closed the port.
- Inno Setup 6.7.3 compiled `installer\patchwork.iss` into
  `dist\Patchwork-Setup-0.1.0.exe` via `scripts\package.ps1 -SkipBuild`. A silent per-user
  install into a temp folder placed the app, licence, README, icon and uninstaller; the
  installed app started; the uninstaller exited 0 and removed the folder and registry keys.
  The interactive wizard and shortcuts were not clicked through.
- Live GitHub write actions and most other screens were not exercised; use the checklist
  below.

## Manual end-to-end verification checklist

Run these steps on a Windows 10 1809+/Windows 11 machine with Git for Windows in `PATH`.

1. **Authentication.** Sign in with a personal access token (create one with the scopes
   listed in `docs/GITHUB_API.md`), then confirm the dashboard loads. Sign out, then test
   the OAuth device flow with a real OAuth app client ID. Check that the token is stored
   in Windows Credential Manager and never shown in the UI or logs.
2. **Accounts.** Add a second account, switch between accounts, confirm account-scoped
   views reset cleanly, and confirm account removal deletes the saved credential.
3. **Rate limit and permission failures.** Use a token with limited scopes and try a
   write action; confirm the error message is actionable. Check the API remaining count
   in the status bar after requests.
4. **Repository management.** Create a repository, edit its description and topics, star
   and unstar, fork, then archive and unarchive it. Delete a throwaway repository.
5. **Repository browsing.** Open a repository with a README, folders, images and large
   files. Check the file explorer, markdown rendering (headings, lists, tables, code
   blocks, links, images), image preview, commit history, branches, tags, issues, pull
   requests, releases, Actions and settings tabs.
6. **Local Git.** Clone a repository, add an existing repository, and initialize one.
   Edit a file, stage/unstage, discard, commit and amend. Create and switch branches,
   rename and delete a branch, merge (including an intentional conflict and resolution),
   stash and pop, fetch, pull, push, and publish a new branch.
7. **Issues and pull requests.** Create an issue, comment, add labels, assignees and a
   milestone, close and reopen it. Open a pull request, add a review, comment inline,
   resolve a thread, and merge (test merge, squash and rebase on throwaway branches).
8. **Notifications and background sync.** Trigger a notification (for example by
   assigning yourself an issue) and confirm the poll, the Windows toast and mark-read.
9. **Ports and tunnels.** Open a local repository, go to **Ports & tunnels**, confirm app and service ports (for example svchost and Spotify) are hidden by default, toggle **All ports** and back, and press **Change folder…** to choose another folder. Run `python -m http.server 8000` from the presets and confirm the job starts in the chosen folder, the port `:8000` is detected and the output panel fills. Stop the job. If `cloudflared` is installed, start a quick tunnel for port 8000 and open the `trycloudflare.com` URL from the screen.
10. **Actions.** Open a repository with workflows, start a run, watch its status, open
   job logs, cancel a run, rerun it.
11. **Search, profiles, gists, organizations.** Search each category, open a profile
    (avatar and profile README should load), open organizations and gists.
12. **Developer tools.** Use the terminal, editor (open, edit, save local and remote,
    find/replace), commit graph, blame, compare, workspaces, port manager (run
    `npm run dev` or `python -m http.server 8000` in the open repository and confirm the
    port is detected; start a cloudflared tunnel and open its `trycloudflare.com` URL),
    and the command palette.
13. **Settings and appearance.** Switch themes and accent colors, change editor/terminal
    settings, remap a shortcut, and confirm the changes apply and persist after restart.
14. **Windows integration.** Test a `patchwork://repo/owner/name` link, minimize to the
    taskbar, check the taskbar icon, and confirm a second launch focuses the first
    instance.
15. **Updates.** Point the update repository at the real release repository, check for
    updates, press **Update and restart**, confirm, and verify that Patchwork downloads
    the package, closes, installs the new version in place, starts again in the new
    version and leaves `last-update.log` in `%LOCALAPPDATA%\Patchwork\updates`.
16. **Interrupted operations.** Stop a clone or fetch mid-way, then retry; confirm the
    error is reported and the local repository is still usable.

## Test data policy

Production code paths contain no mock or sample data. Every repository, issue, pull
request, notification, commit and port shown in the app comes from GitHub, local Git, or
the operating system. The unit tests use temporary data they create themselves in the
system temp folder.
