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

171 unit tests are defined in the source. All 171 pass in the latest run on 2027-01-02
after the v1.3.0 feature update (143 tests from v1.2.0 plus 28 new tests for the Markdown
composer, pull request review logic, Actions dispatch input parsing, DNS import/export,
clone options, background update timing, quick-open grouping, terminal search and
selection, Git identity overrides and Git flows). The suite
includes the Cloudflare client/credentials/DNS validation/update handler tests, local and
custom template tests, GitHub template generation, Git command history redaction and
storage, clone progress and cancellation, branch tracking/stash conflict Git behaviour,
commit search, new database table tests and expanded keyboard shortcut tests from earlier
updates.

| Module | Tests | What they verify |
|---|---|---|
| `src/auth/mod.rs` | `secret_debug_is_redacted`, `token_response_error_mapping` | Secrets never appear in `Debug` output; OAuth token error responses map to readable messages |
| `src/config.rs` | `binding_parses_modifiers_and_key`, `default_shortcuts_are_unique_and_parseable`, `settings_roundtrip_preserves_shortcuts`, `tutorial_done_defaults_false_and_roundtrips` | Shortcut strings parse into modifiers + key; all default shortcuts parse, are unique, use Ctrl/Alt or a function key and have descriptions; settings survive a JSON round trip with shortcuts; the tutorial completion flag defaults to false, survives a round trip and loads from older settings files without the field |
| `src/icons.rs` | `font_awesome_icons_render_with_fill_color`, `unknown_fa_name_falls_back_to_stroke_icon` | Embedded Font Awesome SVG files have path data and inherit the requested fill colour; an unknown `fa-` name falls back to the original stroke icon |
| `src/ui/tutorial.rs` | `tutorial_has_all_steps_with_unique_titles`, `guest_hint_appears_only_on_github_step`, `tutorial_state_clamps_steps_and_detects_last_page`, `tutorial_state_advances_backs_and_detects_finish` | Six tour steps exist with unique titles and at least one tip each; the guest hint appears only on the GitHub step; step bounds and the last-page check are correct; Next advances to the last step and requests finish, and Back stops at the first step |
| `src/db.rs` | `settings_and_accounts_roundtrip`, `http_cache_roundtrip`, `workspaces_and_repos`, `recent_repos_are_ordered_by_visit`, `local_register_keeps_order_and_ignores_duplicates`, `alerts_and_local_repos`, plus v0.1.5 git history and template tests | SQLite schema and queries: settings, accounts, HTTP cache with TTL, workspaces and their repositories, recent visits, alert baselines, local repository list, registering detected repositories without duplicates or order changes, Git command history list/search/filter/clear, Cloudflare credential metadata, and custom local template CRUD |
| `src/git.rs` | existing Git tests plus `stash_pop_sync_success_and_conflict_retains_stash`, `branch_tracking_push_upstream_and_delete_remote_tracking`, `log_search_filters_messages_authors_dates_and_refs` | Real `git` CLI operations in temp repositories: init, status (porcelain v2), stage/unstage, commit, diff, discard, partially staged files, branch/merge conflicts, stash, tags, remotes, identity, clone, clone-folder scanning, diff parsing, stash pop keeping the stash on conflict, branch upstream tracking/push/delete remote-tracking ref, and `git log` search by message/author/date/all-refs |
| `src/github/mod.rs` | `link_header_next_page`, `url_building_and_encoding`, `error_messages_are_actionable`, `custom_accept_replaces_default_json_accept` | Pagination header parsing, request URL construction/encoding, actionable error text for HTTP failures, and exactly one `Accept` header when a custom media type is requested (fixes release installer downloads) |
| `src/github/graphql.rs` | `graphql_camel_case_fields_deserialize` | GraphQL pinned and contribution responses deserialize camelCase fields (`nameWithOwner`, `totalContributions`, `contributionCount`, `contributionDays`, `stargazerCount`, …) into their structs |
| `src/github/sealed_box.rs` | `sealed_box_roundtrip`, `sealed_box_rejects_bad_key` | libsodium sealed-box encryption used for repository secrets/variables round-trips and rejects malformed keys |
| `src/github/types.rs` | `issue_repo_name_from_urls`, `content_decoding_ignores_newlines`, `event_summaries`, `notification_subject_number`, `review_threads_flatten_graphql_shape` | GitHub JSON model helpers: URL parsing, base64 content with embedded newlines, event summaries, notification URLs, GraphQL review-thread flattening |
| `src/cloudflare/` (new) | client, credentials, types, error tests (23 tests) | Official Cloudflare API URL/JSON models, DNS record validation and proxiable types, TTL labels, token verification/error mapping, least-privilege permission guidance, credential reference helpers and rate/error messaging; no network calls |
| `src/clone.rs` (new) | clone tests (9 tests) | Progress parsing from `git clone --progress` output (receiving/compressing/resolving, percentages and byte counts), URL sanitization (credentials stripped), cancellation and partial-folder cleanup |
| `src/git_history.rs` (new) | redaction, truncation, safe invocation and recording tests | Credentials/tokens/URL userinfo/sensitive args are redacted before storage, long output is truncated, repository names are cleaned, and recorded rows retain status/output without secrets |
| `src/templates.rs` (new) | built-in templates, validation and scaffolding tests | Built-in templates and license texts (None/MIT/Apache-2.0), project/license validation and real local project file creation (README, `.gitignore`, LICENSE, optional `git init`) in temp folders |
| `src/github/rest_repos.rs` / `src/github/rest_misc.rs` / `src/github/types.rs` (new tests) | template generation, generated release notes and PR merge helpers | Request payload/endpoint shapes and response parsing for generate-from-template and generated release notes; `Issue::is_merged_pr()` |
| `src/update/cloudflare.rs` (new) | 3 handler unit tests | DNS form validation errors, proxiable toggle behavior and permission hint selection in update logic |
| `src/update/templates.rs` (new) | 4 handler unit tests | Custom template row conversion, license/owner validation, custom extra-file JSON parsing and newline unescaping |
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

- **v0.1.5:** not viewed on screen in this session. The branch manager, stash manager, release assets/generated notes, templates, Git command history, Cloudflare manager, clone progress dialog, recent-repository recovery and commit search compile and their logic is covered by the unit tests above. Live GitHub and Cloudflare API calls for these features were not executed in this session; follow the checklist below on a test account.
- **v0.1.6:** the sign-in screen was redesigned as a quiet full-window canvas with the Patchwork wordmark, a compact method picker and no in-app header or status bar, matching the website. It compiles and all 131 unit tests pass, but the refreshed screen was **not viewed on screen** in this session; check it in both dark and light themes, with saved accounts, error banners and the OAuth device-code state.
- **v0.1.7:** the Dashboard is now a minimal website-style landing page with the large wordmark and three section buttons, and the sidebar is condensed into Home, GitHub, Local, Tools and Cloudflare groups. It compiles and all 131 unit tests pass, but the new Dashboard and sidebar were **not viewed on screen** in this session; check Home in dark and light themes, all three buttons (Local, Repositories, Cloudflare), the removed sidebar duplicates and access to them from Profile, the header search box, the account chip and the command palette.
- **v1.0.0:** the whole interface takes inspiration from Google Material 3: layered tonal surfaces and outlines, full-pill filled/tonal/outlined/text buttons, active navigation and tab pills, large page titles with supporting lines, rounded search fields and dialogs, a clickable home brand, a sidebar toggle and screen name when the sidebar is hidden, a clickable Hide sidebar footer row, and restyled Dashboard, sign-in, command palette, Settings navigation, Repositories, Local, repository header and Editor page headers. Disabled buttons use a neutral fill with readable secondary text, pressed filled buttons use a darker fill, and light-theme accents are darkened to meet 4.5:1 contrast for filled and tonal controls. The theme tests were updated for the new tonal surfaces and include `light_theme_controls_meet_contrast` across all five accents. At the minimum window width the top bar search is narrower, the brand collapses to its logo when the sidebar is hidden, and the Local, repository and Editor action buttons use separate rows so they fit beside the widest sidebar. It is published in release v1.0.0 (tag commit `ed75fba`, installer `Patchwork-Setup-1.0.0.exe`, 11,331,500 bytes, SHA-256 `0bfe467cdb90d2336d4dc35c3a0ab63cfc9ec2bad1379eb7f27d989120a68060`), compiles and all 132 unit tests pass, but the refreshed UI was **not viewed on screen** in this session; follow checklist item 23 and check at least one screen in each theme (Midnight, Graphite, Patchwork Dark, Patchwork Light) and with the maximum sidebar width.
- **v1.1.0 (2027-01-02):** the sidebar uses Font Awesome Free Solid icons, repository search results and repository cards show the owner's avatar when loaded (otherwise a Font Awesome users icon) at the same size as the old repository icon, top-bar icon buttons have tooltips, the Dashboard has icon buttons, a guest card and a tour button, and a six-step welcome tour opens automatically after a first sign-in and when continuing as a guest (saved with `Settings.tutorial_done`; reopenable from Dashboard, Settings → About, Commands and the palette). The changes compile and all 139 unit tests pass, including the seven new tests listed above; the updated UI was **not viewed on screen** in this session. It is published in release v1.1.0 (tag commit `9efd729`, installer `Patchwork-Setup-1.1.0.exe`, 11,349,602 bytes, SHA-256 `c6e27f3f04b7c23a8726169109367acc289d477acb9ddc0292b226c2ebea9768`). Check the sidebar icons in active and inactive states, repo owner avatars and fallback icons in Search → Repositories and Repositories → Explore, the tour in signed-in and guest modes (Next/Back/Skip/keyboard, minimum window size, dark and light themes), and the guest **Sign in** controls.
- **v1.2.0 (2027-01-02):** the interface is less cluttered: a 52 px top bar (no help button, avatar-only account button with tooltip), a sidebar whose compact rows fit every destination plus Settings and a compact collapse button at 900 px height, a 24 px status bar showing only repository state and a low GitHub API quota warning, compact page headings without divider rules, tighter shared buttons/tabs/cards/empty states, and compact icon-only refresh buttons with tooltips across screens. Local has a short-name repository picker (duplicate names add the parent folder, colliding names fall back to the full path, repeated saved paths are collapsed), a single metadata line with path, tracking, ahead/behind, detached commit or no-branch text (the path clips first), a compact sync row (Publish replaces Push and Force push on unpublished branches) and one shortcut row (Explorer, Editor, Terminal, GitHub, Browser). Branches, Stashes, Repositories, Workspace, Editor, Settings, Notifications, Issues, Pull requests, Activity, Templates, Social, History, Compare, Actions, Cloudflare and remote repository headers drop repeated actions, extra helper cards and divider rules; the command palette drops row group labels and uses tighter rows; the welcome tour points to Commands for shortcuts. It compiles and all 143 unit tests pass, including four new `ui::local::tests::picker_*` tests; it is published in release v1.2.0 (tag commit `9b9f7ff`, installer `Patchwork-Setup-1.2.0.exe`, 11,316,760 bytes, SHA-256 `0416e7a7e7c103ff89a2d042e8623faefa4c3e8de5d791d04ee2aac1ee811e5e`). The Dashboard, Local repository list, Local repository Changes view, Branches, Stashes, Settings, Workspace, Editor and command palette were viewed in a debug build at 1440×930 in the Midnight theme. Remote repository headers, Repositories cards, Notifications, Issues, Pull requests, Cloudflare, Social, Templates, Activity, History, Compare, the welcome tour, hover tooltips, light themes and the minimum 1040×660 window with a wide sidebar were **not re-viewed** on screen after this change; check them before the next UI release.
- **v1.3.0 (2027-01-02):** the sidebar is consolidated into 12 destinations in four groups with hub tab strips (Repositories | Templates, Issues | Pull requests, Local changes | Branches | Stashes, History | Compare | Command history); the top bar, Dashboard wordmark and window/installer icons use the brand kit; new issues and pull requests use a multi-line Markdown composer with preview, attachments and height controls; editor tab size, word wrap, line numbers, terminal font size, Git identity fields and workspace overrides apply; Local Git adds init, remote, tag, Undo last commit and rebase/cherry-pick/revert start/continue/abort actions; the palette auto-focuses and `Ctrl+P` opens quick open; background update checks run every 24 hours with a title-bar update button; PR Files changed adds line/range comments, suggested changes and pending review batching; Actions adds `workflow_dispatch` inputs, live log refresh and artifacts; workspace batch actions, editor Markdown preview/go-to-line/save all, terminal search/row-range selection/font size and the Space key fix, Cloudflare DNS import/export/bulk edits, Pages rollback and tunnel routes, clone branch/depth/submodule options and Projects v2 editing are included. The changes compile and all 171 unit tests pass, including 28 new tests. In a debug build at 1440×930 in the Midnight theme the compact sidebar, hub tabs, quick open with a focused search box, Dashboard brand wordmark and terminal were viewed; typing `echo hello` with Space and Enter showed the correct output. Other new panels and live GitHub, Cloudflare and update-install actions were **not** viewed or run. The Restore workspace toggle is saved but still does not control startup. Published in release v1.3.0 (tag commit `e04237a`, installer `Patchwork-Setup-1.3.0.exe`, 11,454,174 bytes, SHA-256 `d3940d5753d730c1a1f0520c1bd1e0fb894756710f9b62384aff03acc7fbe552`).

- `cargo build` succeeds and produces `target\debug\patchwork.exe`.
- The v0.1.4 release script ran on 2027-01-01: all 72 unit tests passed, it built `dist\Patchwork-Setup-0.1.4.exe` (10,815,567 bytes, SHA-256 `b0bb01a51bebf161c8da31319f081b061cbdc560e434d915a49a71fb7e69adce`), pushed commit `093981d` and tag `v0.1.4`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.4 with the installer asset.
- The v0.1.5 release script ran on 2027-01-01: all 131 unit tests passed, it built `dist\Patchwork-Setup-0.1.5.exe` (11,203,253 bytes, SHA-256 `74aac5ef294b15fe7fccabb23e7de7b07bd18020ddcefa37c60ee1b99b628f6a`), pushed commit `a1f19ec` and tag `v0.1.5`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.5 with the installer asset uploaded and the release notes curation applied.
- The v0.1.6 release script ran on 2027-01-01: all 131 unit tests passed, it built `dist\Patchwork-Setup-0.1.6.exe` (11,327,783 bytes, SHA-256 `b29b62df6a43604f98a459752f8dd9766fb1a730e202f7fe72c7cf7c597f0275`), pushed commit `9fce817` and tag `v0.1.6`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.6 with the installer asset uploaded and the release notes curation applied. `scripts/make-icon.ps1` also regenerated the icon and wordmark assets and checked all five expected files.
- The v0.1.7 release script ran on 2027-01-01: all 131 unit tests passed, it built `dist\Patchwork-Setup-0.1.7.exe` (11,315,508 bytes, SHA-256 `af5b58af91892c55fed29d9eee5ef3291c63c493cd3190cb8637c9f74d446b8e`), pushed commit `47a51e9` and tag `v0.1.7`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.7 with the installer asset uploaded and the release notes curation applied.
- The v1.0.0 release script ran on 2027-01-01: all 132 unit tests passed, it built `dist\Patchwork-Setup-1.0.0.exe` (11,331,500 bytes, SHA-256 `0bfe467cdb90d2336d4dc35c3a0ab63cfc9ec2bad1379eb7f27d989120a68060`), tagged commit `ed75fba` as `v1.0.0` (Cargo.toml already contained 1.0.0, so no version commit was made), pushed `main` and tag `v1.0.0`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.0.0 with the installer asset uploaded and the release title and notes replaced with a curated summary. The release script was run a second time after its first attempt was stopped during the release build; the second run completed with exit code 0.
- The v1.1.0 release script ran on 2027-01-02: all 139 unit tests passed, it built `dist\Patchwork-Setup-1.1.0.exe` (11,349,602 bytes, SHA-256 `c6e27f3f04b7c23a8726169109367acc289d477acb9ddc0292b226c2ebea9768`), committed `Release v1.1.0` (`9efd729`), pushed `main` and tag `v1.1.0`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.1.0 with the installer asset uploaded and the release title and notes replaced with a curated summary.
- The v1.2.0 release script ran on 2027-01-02: all 143 unit tests passed, it built `dist\Patchwork-Setup-1.2.0.exe` (11,316,760 bytes, SHA-256 `0416e7a7e7c103ff89a2d042e8623faefa4c3e8de5d791d04ee2aac1ee811e5e`), committed `Release v1.2.0` (`9b9f7ff`), pushed `main` and tag `v1.2.0`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.2.0 with the installer asset uploaded and the release title and notes replaced with a curated summary.
- The v1.3.0 release script ran on 2027-01-02: all 171 unit tests passed, it built `dist\Patchwork-Setup-1.3.0.exe` (11,454,174 bytes, SHA-256 `d3940d5753d730c1a1f0520c1bd1e0fb894756710f9b62384aff03acc7fbe552`), committed `Release v1.3.0` (`e04237a`), pushed `main` and tag `v1.3.0`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v1.3.0 with the installer asset uploaded and the release title and notes replaced with a curated summary.
- Live update download probe on 2027-01-01: the real `GitHub::download_release_asset` code path (API asset URL, token, `Accept: application/octet-stream`, cross-host redirect) downloaded the v0.1.3 asset: 10,801,784 bytes starting with `MZ` (a valid PE installer). The full helper-driven install and restart over an installed app was not run.
- The v0.1.3 release script ran on 2027-01-01: all 70 unit tests passed, it built `dist\Patchwork-Setup-0.1.3.exe` (10,801,784 bytes, SHA-256 `6a7f71037b27d78336ac94c425d07536236b83703cdc0f9039fd337f6e993049`), pushed commit `6cc7f03` and tag `v0.1.3`, and published https://github.com/Plutonium-Workshop/patchwork/releases/tag/v0.1.3 with the installer asset.
- `cargo test --lib` passed 131 of 131 unit tests on 2027-01-01 (the 72 tests from v0.1.4 plus 59 new tests for Cloudflare, templates, Git command history, clone progress, Git branch/stash/search behaviour, new database tables and expanded shortcuts). The v1.0.0 UI refresh added one test, so the suite had **132 passed, 0 failed**, including `theme::tests::light_theme_controls_meet_contrast` for all five light-theme accents. The v1.1.0 UI update added seven tests, so the suite had **139 passed, 0 failed** (2027-01-02): two for the Font Awesome icon set, four for the tutorial content/state and one for the tutorial-completion setting. The v1.2.0 UI update added four `ui::local::tests::picker_*` tests for the repository picker labels, so the suite now has **143 passed, 0 failed** (2027-01-02). The v1.3.0 feature update added 28 tests for the Markdown composer, pull request review logic, Actions dispatch inputs, DNS import/export, clone options, background update timing, quick-open grouping, terminal search/selection, Git identity overrides and Git flows, so the suite now has **171 passed, 0 failed** (2027-01-02).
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
   listed in `docs/GITHUB_API.md`), then confirm the Dashboard landing page appears with
   **Continue locally**, **Continue with GitHub** and **Continue with Cloudflare**, and
   that each button opens its section (Local, Repositories, Cloudflare). Check the
   condensed sidebar and that Activity opens from Profile, Search from the header box,
   Profile from the account avatar, and Gists and Organizations from the command palette.
   Sign out, then test the OAuth device flow with a real OAuth app client ID. Check that
   the token is stored in Windows Credential Manager and never shown in the UI or logs.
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
17. **Branch and stash managers.** On a test repository, switch/create/rename/delete branches (including unmerged delete refusal and force delete confirmation), set an upstream, push/pull, compare branches, checkout and merge a remote-tracking branch, and delete a remote-tracking ref. Create a stash with a custom message and untracked files, view its diff, apply, pop, drop, and create a conflict to confirm the stash is kept and the banner opens Local changes.
18. **Release manager.** In a test repository create a draft and a published release with tag/target suggestions, generate notes using a previous tag, upload a small asset, download it through Patchwork, delete an asset and delete a release (both confirmations). Check draft/prerelease badges and busy states.
19. **Templates.** Search GitHub template repositories with `template:true`, generate a repository from a template into your account, and create local projects from built-in and custom templates with each license option, checking files on disk and optional Git initialization.
20. **Git command history and commit search.** Run fetch/pull/push/commit/branch/stash actions, confirm they appear in Command history with results and redacted invocations (a remote URL with credentials must not show the secret), search/filter/clear, and inspect output. In History, search by message, author, date from/to and all refs, then open a matching commit and view its files/diffs.
21. **Clone progress and recent repositories.** Clone a repository, watch stage/percentage, cancel a second clone and confirm the incomplete folder is removed and the app stays responsive, then move a saved local repository folder and use **Locate…** and **Remove** from the Local list.
22. **Cloudflare manager.** Connect a test Cloudflare account with a least-privilege API token, verify token validation and permission errors, switch between two connections, disconnect (confirmation), browse Overview, search/filter DNS records and create/edit/delete a record with proxy toggle and TTL, view Workers/Pages/Tunnels and delete a disposable resource with confirmation, and inspect analytics charts across time ranges. Confirm the token never appears in logs, UI, files or Git command history and is removed from Windows Credential Manager on disconnect.
23. **Material 3 interface and navigation.** In each theme and accent choice (and at the default and maximum sidebar width), check the 52 px top app bar (brand home button, back, compact search, tonal Commands button, bell with unread count, round account avatar button with tooltip, guest badge and Sign in button), the navigation drawer (all destinations and Settings visible at 900 px height, grouped labels, active accent-colored pill, Settings footer with compact sidebar toggle), the 24 px status bar, and the current screen name plus sidebar button shown after hiding the sidebar. Check that disabled buttons remain readable in every theme and that the compact Local, repository and Editor header actions fit with the sidebar at its widest. Check the Dashboard (wordmark, Choose where to work line, three pill buttons open Local, Repositories and Cloudflare), the sign-in screen, command palette (no group labels, compact rows), dialogs and modals (rounded large shape), Settings navigation and Appearance cards (selected border only, no Active/On badges), scrollbars, tabs, filter pills and form fields with focus rings. Confirm text contrast in light and dark themes and that no action buttons, paths or badges overflow their headers, including the Local repository header with its short picker labels.

## Test data policy

Production code paths contain no mock or sample data. Every repository, issue, pull
request, notification, commit and port shown in the app comes from GitHub, local Git, or
the operating system. The unit tests use temporary data they create themselves in the
system temp folder.
