# Patchwork — User Guide

This guide explains how to use each screen of Patchwork. Every shortcut and menu item listed here exists in the code (`src/update/mod.rs`, `src/config.rs`, `src/app.rs`). Feature status and known gaps are tracked in [IMPLEMENTATION_TRACKER.md](IMPLEMENTATION_TRACKER.md).

## 1. First start and sign-in

Patchwork starts with the **Sign in** screen: a quiet full-window canvas with the Patchwork wordmark, a small centred form and no card or side panels, matching the website. **Sign in with GitHub** is the main action; a personal access token is the fallback.

| Method | Steps |
|---|---|
| Sign in with GitHub (default) | Press **Sign in with GitHub**. Patchwork opens `https://github.com/login/device` in your browser, copies the short code to your clipboard and shows the code on screen. Paste the code on GitHub and approve Patchwork; Patchwork finishes sign-in automatically. **Copy code** and **Open GitHub** stay available if the browser does not open. **Cancel sign-in** stops polling. Builds without a built-in client ID show a client ID field first; Patchwork saves the typed ID after GitHub accepts it. |
| Personal access token (PAT) | Press **Use a personal access token instead**, paste a token, press **Sign in** (or press Enter in the token field). Patchwork checks it with `GET /user` and reads the granted scopes. **Create a token on GitHub** opens the token form with the recommended scopes pre-selected: `repo read:org gist notifications workflow read:user user:email`. Press **Use GitHub sign-in instead** to go back. |

- **Sign in with GitHub** uses GitHub's device flow and Patchwork's built-in OAuth App client ID (public; no client secret), so the button needs no setup. Builds without a built-in app keep the client ID field on the sign-in screen, so a wrong ID can always be corrected. Settings → Accounts → GitHub sign-in app holds an optional client ID override (open Settings after **Continue as guest** or sign-in); a saved value takes priority over the built-in app.
- Both methods request the same permissions (`repo read:org gist notifications workflow read:user user:email`). Unlike a classic token, the GitHub button cannot drop scopes you do not want, and it does not grant `delete_repo`, `user:follow` or `admin:org`.
- The token input is masked. The **eye** button shows or hides the text.
- **Continue as guest** opens the app without a GitHub account. Local Git, the editor and the terminal work; GitHub screens show sign-in hints or errors. Entering guest mode opens the welcome tour first. While in guest mode, the top bar shows a **Guest** badge and a **Sign in** button, and the Dashboard shows a guest card with another **Sign in** button that returns to this screen.
- If your saved token stops working, a banner explains it. Sign in again.
- Tokens are stored only in **Windows Credential Manager** (service `Patchwork.GitHub`, target `account-<GitHub user id>`). The database stores account metadata only. Tokens are never written to logs, settings files or the UI.

**Using your own OAuth App (optional):**

1. Sign in to GitHub and open <https://github.com/settings/developers> (or the organization's **Settings → Developer settings**). Choose **OAuth Apps → New OAuth App**.
2. Enter **Application name** `Patchwork`, **Homepage URL** `https://github.com/Plutonium-Workshop/patchwork` and **Authorization callback URL** `http://127.0.0.1`. Device Flow does not use the callback URL, but GitHub requires a value.
3. Choose **Register application**. On the app page, tick **Enable Device Flow** and confirm.
4. Copy the **Client ID** (public; no client secret is needed). To use your own app instead of the built-in one, put it in `BUILTIN_CLIENT_ID` in `src/auth/mod.rs`, or build with `PATCHWORK_GITHUB_CLIENT_ID=<client id>` (`PATCHWORK_GITHUB_CLIENT_ID` takes priority). You can also enter it on the sign-in screen (builds without a built-in app) or in Settings → Accounts → GitHub sign-in app.

### Accounts

- **Settings → Accounts** lists saved accounts. Each row shows the login, name, active badge and granted scopes.
- **Switch** changes the active account and reloads the current screen.
- **Sign out** asks for confirmation, then deletes the stored credential for that account.
- When the login screen shows saved accounts, you can also switch from there.
- The account avatar in the top bar opens your profile. Click **Settings** to manage accounts.

## 2. Window and navigation

- Patchwork uses the standard Windows title bar and its normal **minimise**, **maximise/restore** and **close** buttons. Drag the native title bar to move the window.
- The sign-in screen hides the in-app header and status bar for a quiet full-window layout that matches the website. Press `Ctrl+K` there to open the command palette (for example, to change the theme or accent); other shortcuts are paused until you sign in or continue as guest.
- The interface uses a Material 3-inspired design: layered tonal surfaces, rounded pill buttons and navigation indicators, large page titles with a supporting line, rounded inputs, cards and dialogs, and clear outlines. All themes and accent colors keep these shapes.
- Below the native title bar, the 52 px top app bar shows the **Patchwork** brand button (click it to return Home), the **back** button (shown when there is history), a compact search box (Enter searches), the tonal **Commands** button, the **notification bell** with its unread count and a round account avatar button (click it to open your Profile). Icon-only buttons (back, sidebar, bell, refresh and the account avatar) show a short tooltip on hover. In guest mode, the search box, bell and account button are replaced by a **Guest** badge and a **Sign in** button. Keyboard shortcuts are listed in Settings → Shortcuts and in Commands (`Ctrl+K`).
- When the sidebar is hidden, the top app bar also shows a round **sidebar** button to show it again and a chevron with the current screen name (for example **› Repositories**); the Patchwork brand shrinks to its logo so the bar stays compact at the minimum window width.
- Loading indicators, input focus borders and hover states give the interface a more fluid feel. Screen changes and lists keep the same layout, so nothing moves unexpectedly.
- Opening and closing things uses short, subtle motion: the command palette and dialogs ease down a few pixels while their dimmed backdrop fades in (and reverse while closing), a new screen fades in briefly, toasts rise into place, and an expanded output panel fades in. These transitions run at 30 fps only while they are moving.
- The sidebar (navigation drawer) starts with **Home** and then has 12 destinations in three groups: **GitHub** (Repositories, Issues & PRs, Actions, Notifications), **Local** (Changes, History, Workspace) and **Tools** (Editor, Terminal, Ports & tunnels, Cloudflare). Related screens share tab strips at the top: **Repositories | Templates**, **Issues | Pull requests**, **Local changes | Branches | Stashes**, and **History | Compare | Command history**. Existing routes, shortcuts and deep links still open the matching hub and tab. Every sidebar destination (including **Settings**) uses Font Awesome Free Solid icons at 17 px. The current screen has an accent-colored pill indicator and matching accent icon (mint by default, or your chosen accent color). Compact rows keep every destination, **Settings** and the collapse button visible at 900 px window height. Activity opens from Profile, Search from the top search box, Profile from the account avatar, and Gists and Organizations from the command palette (`Ctrl+K`). The footer keeps **Settings** beside a compact sidebar button with the tooltip **Hide sidebar (Ctrl+B)**; press `Ctrl+B` or use the top-bar sidebar button to show it again. The sidebar width comes from Settings → Layout (default 256 px).
- **Welcome tour:** first-time users and guests get a six-step tour in a centered overlay with a dimmed backdrop. It covers the sidebar and top bar, GitHub screens and owner avatars, local Git, daily tools and help. Use **Next**, **Back** or **Skip tour**; the keyboard arrows move between steps, `Enter` advances and `Esc` closes the tour. **Finish tour** and **Skip tour** save completion in settings, so the tour does not open automatically again for that setup. Guests still see it each time they choose **Continue as guest**. Reopen it at any time from the Dashboard (**New here? Take the 6-step tour**), Settings → About (**Show welcome tour**) or the command palette (**Show welcome tour**). Open Commands or Settings → Shortcuts for the shortcut list; the welcome tour is separate.
- The 24 px status bar at the bottom shows only the current local repository, branch, changed-file count and ahead/behind counts. A GitHub API quota warning appears there only when the remaining quota is low. Active theme, accent and version are shown in Settings.

## 3. Keyboard shortcuts

Default shortcuts (change them in **Settings → Shortcuts**):

| Action | Default |
|---|---|
| Open command palette | `Ctrl+K` |
| Quick open repositories, branches and settings | `Ctrl+P` |
| Show keyboard shortcuts | `Ctrl+/` |
| Toggle sidebar | `Ctrl+B` |
| Open Settings | `Ctrl+,` |
| Refresh current view | `F5` |
| Refresh local repository data | `Ctrl+R` |
| Open a local repository folder | `Ctrl+O` |
| New terminal session | `Ctrl+Shift+T` |
| Go to Dashboard | `Ctrl+1` |
| Go to Local changes | `Ctrl+2` |
| Go to Commit History | `Ctrl+3` |
| Go to Repositories | `Ctrl+4` |
| Go to Issues | `Ctrl+5` |
| Go to Pull requests | `Ctrl+6` |
| Go to Notifications | `Ctrl+7` |
| Go to Branch manager | `Ctrl+Shift+2` |
| Go to Stash manager | `Ctrl+Shift+3` |
| Go to Repository templates | `Ctrl+Shift+4` |
| Go to Cloudflare | `Ctrl+Shift+9` |
| Create a commit | `Ctrl+Shift+M` |
| Fetch from the remote | `Ctrl+Shift+F` |
| Pull the current branch | `Ctrl+Shift+L` |
| Push the current branch | `Ctrl+Shift+U` |
| Create a new branch | `Ctrl+Shift+B` |
| New terminal in the current repository | `` Ctrl+` `` |
| Save editor file | `Ctrl+S` (Editor screen) |
| Find in editor file | `Ctrl+F` (Editor screen) |
| Go back | `Alt+←` |

All bindings can be changed in **Settings → Shortcuts**, which lists every action, its current binding and a **Change**, **Cancel** and **Reset** control. The same list is reachable with `Ctrl+/` or from Commands (`Ctrl+K`). New bindings must use `Ctrl` or `Alt`, so global shortcuts never take plain typing keys from text fields.

Other keyboard behaviour:

- **Command palette:** focuses its search box on open. `↑`/`↓` select, `Enter` runs, `Esc` closes. `Ctrl+P` opens quick open, which lists only repositories, local repositories, branches and settings sections.
- **Dialog open:** `Esc` closes it, `Ctrl+Enter` submits it.
- **Issue / pull request overlay or Actions run detail:** `Esc` closes it. In the editor, `Esc` closes the find bar when it is open.
- **Terminal focused:** all keys go to the shell, including Space. `Ctrl+Shift+C` copies the screen text, `Ctrl+Shift+V` pastes, `Ctrl+Shift+F` opens scrollback search, `Ctrl+Shift+Escape` releases keyboard focus back to the UI. `Ctrl+` plus a letter is sent as a control character.
- **Shortcut capture:** while recording a new shortcut, `Esc` cancels. The recorded binding must contain `Ctrl` or `Alt`, because global shortcuts without them would swallow normal typing. Plain-key bindings are ignored as global shortcuts.

## 4. Command palette

Press `Ctrl+K` or click **Commands**. The palette searches in one list:

- Navigation to every screen and to your profile.
- Actions: refresh, toggle sidebar, new terminal, go back, check for updates, clear HTTP cache, open remote repository settings.
- Themes and accent colours.
- Recently visited and loaded repositories, local repositories, workspaces (switch, new workspace).
- Local Git commands while a repository is open: fetch, pull, push, publish, new branch, refresh status, open in Explorer/editor/terminal, add to workspace.
- Other accounts (switch), open file in editor, save file.

The search box focuses automatically when the palette opens. Type to filter (fuzzy match, prefix matches rank higher). `Enter` runs the highlighted command. Press `Ctrl+P` for quick open: it uses the same box but shows only repositories, local repositories, branches and settings sections; `Ctrl+K` opens the full palette again.

## 5. Dashboard (Home)

The Dashboard is a quiet landing page that keeps the Patchwork website feel with Material 3-style buttons: a solid canvas (pure black in dark themes), the large Patchwork wordmark, a short **Choose where to work** line and three pill buttons, each with an icon. **Continue locally** is accent-filled, **Continue with GitHub** is accent-tonal and **Continue with Cloudflare** is outlined, so the primary choice stands out. All three buttons use the shared Material 3-style button states, and light-theme accents are darkened for readable contrast. Below them, a short line explains that Local Git works without an account and that GitHub tools need sign-in. Guests also see a guest card with a **Sign in** button, and everyone sees a **New here? Take the 6-step tour** button.

When Patchwork knows a local repository to continue, a **Where you left off** card appears below the buttons. It shows the open repository, or the most recently opened repository whose folder still exists; folders that were only detected and never opened are skipped. The card shows the repository name, path and last-opened time, with **Open repository** to open it in Local changes and, when VS Code is installed (found in the default user or system install folder, or as a `code.exe`, `code.cmd` or `code.bat` launcher on PATH), **Open in VS Code** to open the folder in VS Code.

| Button | Opens |
|---|---|
| **Continue locally** | Local Git (Local changes, or the Local repository list when no repository is open) |
| **Continue with GitHub** | Repositories (the main GitHub tab) |
| **Continue with Cloudflare** | Cloudflare manager |

The earlier GitHub dashboard panels (activity feed, pinned repositories, contribution calendar, trending repositories, recently visited repositories and notifications summary) are no longer shown on the Dashboard. Contributions and pinned repositories remain in Profile, Activity opens from Profile, and Notifications open from the bell or the sidebar.

## 6. Repositories

**Repositories** has tabs **Mine**, **Starred**, **Explore** and **Recent**, a text filter box, an **Organization** picker, a **Sort** picker, **Refresh** and **New repository**.

- **Organization** lists every owner found in the loaded repositories (plus **All organizations**). Pick one to show only that organization's repositories.
- **Sort** offers **Relevance** (default), **Recently updated**, **Most stars** and **Name (A-Z)**. Relevance ranks matches in the repository name highest, then topics, language, owner/full name and description; stars break ties. With an empty filter box, Relevance shows the most-starred repositories first.
- The text filter, organization filter and sort work together. **Mine** and **Starred** both use them.

- Repositories show visibility, archived/fork badges, description, language, stars, forks, open issues, last update and topics. Cards in Mine, Starred and Explore start with the owner's GitHub avatar when it has loaded, or a Font Awesome users icon otherwise, at the same 16 px size as the old repository book icon. Avatars load from public GitHub URLs and fall back to the users icon while loading or when no image URL exists. Recent cards always show the users icon because recent history stores no avatar URL.
- Row actions: **Open**, **Clone…** (opens the clone dialog with that URL), copy clone URL (`CommandId::CopyText`), and an external-link icon with the tooltip **Open on GitHub** (opens the GitHub page).
- **New repository** opens the create dialog: name, description, private, auto-initialise, `.gitignore` template, licence. On success it opens the new repository.
- **Explore** searches GitHub repositories by keyword and shows results with an **Open** action.
- **Recent** lists recently visited repositories; remove individual entries.

### Repository dialog (clone)

The clone dialog asks for a **URL** and a **destination folder**. The folder defaults to the GitHub folder in Settings → Git (default `Documents\GitHub`), and the dialog previews the destination path. **Clone** starts a background `git clone` and keeps the app responsive. While it runs, the dialog shows the sanitized repository URL, destination, current stage, cloned objects, received bytes, transfer percentage and progress bar with a **Cancel clone** button. Cancel stops the git process and removes an incomplete destination folder created by this clone. Errors appear in the dialog and as a toast, and the dialog stays open so you can fix the URL or folder. The dialog also offers optional clone options: **Branch** (empty uses the remote default), a shallow clone depth (for example `1` keeps only that many recent commits), and **Clone submodules**. On success Patchwork records the clone in Git command history and opens the new local repository. Use the Clone button on a repository header, the Clone button in Repositories, or the Local screen.

### Remote repository screen

The header shows owner/name, visibility/archive/fork badges, description, homepage link, and actions: **Star** (with count), **Watch**, **Fork**, **Clone**, **Browser** (GitHub page), **Refresh**. The tab bar shows counts where loaded:

| Tab | What it does |
|---|---|
| Code | Branch/tag picker, breadcrumb path, **Up**, file and directory list, README preview (rich Markdown, with links resolved relative to the repository branch, and public images and SVG badges downloaded and rendered in place; failed image loads show a chip with the reason and an Open image link). **New file** asks for a path and creates an empty file through the API. **Upload** opens a file picker and commits the chosen file through the API. Opening a file shows the file overlay. |
| Commits | Commit list (short SHA, message, author, time). **Load more** fetches older commits. Click a commit to open the commit overlay with per-file diffs. |
| Branches | Branch list with default/protected badges. Actions: switch ref, rename, delete, and **New branch** (dialog). |
| Tags | Tag list. **New tag**, delete, copy name, create release. |
| Issues | Open/closed switch, **New issue** dialog, issue rows open the issue overlay. |
| Pulls | Open/closed switch, **New pull request** dialog, rows open the PR overlay. |
| Actions | Switches the Actions screen to this repository. |
| Releases | Release list with notes, tag, author, date, draft/prerelease badges and assets. **New release** and **Edit** offer tag and target branch suggestions from loaded tags/branches, draft and prerelease checkboxes, a previous-tag field and **Generate release notes** (uses GitHub's generated-notes API for the tag and optional previous tag, then fills title/body from commits and merged pull requests). Each release has **Upload asset** (file picker, up to 500 MiB in memory), **Delete** (confirmation), and each asset has **Download** (saved through your GitHub authentication, up to 500 MiB), **Delete** (confirmation) and **Open on GitHub**. Actions show a busy state while working. |
| Projects | Projects V2 boards (GraphQL) with field values per item. Signed-in users with write access can **Add item** from the repository, **Move** an item between Status options, and edit text, number, date and single-select fields (**Save field**). Read-only otherwise. |
| Settings | Repository settings: description, homepage, topics, visibility, features (issues, wiki, projects, etc.), default branch and merge options, **Save**. Danger zone: archive/unarchive, transfer, delete (confirmation required). Collaborators, webhooks (add, delete, ping), deploy keys (add, delete), Actions secrets (add, delete), Actions variables (add, edit, delete). |

### File overlay

- Text files: syntax-coloured read-only view with language detection, SHA, branch badge. Actions: **Edit**, **Delete** (with confirmation), **Copy** content, **Raw** / **GitHub** (open in browser), **History**.
- **Edit** opens a quick-edit box and a commit message field. **Commit** sends a real `PUT /contents/...` and refreshes the file. The quick-edit box is single-line, so use the integrated editor (open the repository locally) for multi-line edits.
- **History** lists commits that touched this file; click one to open the commit overlay.
- Images show in an image frame when the bytes decode; binary and too-large files show a clear notice instead.
- Commit overlay: message, author/committer, time, stats, copy SHA, and each file's unified diff.

## 7. Issues

### Global list

Filter tabs **Open**, **Closed**, **All**; search box (Enter or the search button); result count; **Load more**. Rows show repository#number, title, state, author, labels, comment count and update time. Click a row to open the issue overlay.

### Issue overlay

- Title with inline edit; state badge; author; update time.
- **Close** / **Reopen**.
- Labels: chips with remove, picker from repository labels, and a field to create a new label.
- Assignees: **Assign me**, add by login, clear.
- Milestone picker from repository milestones.
- Reactions: add or remove each GitHub reaction type.
- Timeline events (labelled, assigned, referenced, closed, etc.).
- Comments: Markdown body, relative time; **Edit**, **Save**, **Cancel**, **Delete** per comment.
- Composer: text area with controlled notes, **Comment** button. Busy state disables submit. Errors appear in an error box.
- **Compare / New issue** dialogs come from the Issues tab or the Issues screen header.

New issue dialog: title, a multi-line Markdown composer for the body, labels (comma-separated), assignee, and issue template picker when the repository has templates under `.github/ISSUE_TEMPLATE`. The composer has a **Preview** toggle, height controls, and drag-and-drop or **Attach file…** support. Text files are inserted as fenced code blocks; other files are inserted as Markdown links to their local path, because GitHub has no public API to upload issue attachments.

## 8. Pull requests

### Global list

Filters: **Review requested**, **Created**, **Assigned**, **All open**, plus status filters **Closed**, **Merged** and **Drafts** (pagination and counts shown). Rows show merged/open/closed/draft badges, private badge, repository#number, title, labels, branches, author and update time. Click a row to open the PR overlay. The detail view shows labels, requested reviewers, assignees and milestone alongside branches, commits, files, reviews, comments and checks.

### Pull request overlay

Header: title (inline edit), state badge (merged/draft/open/closed), head → base branch badges, tabs **Conversation**, **Files changed**, **Commits**, **Checks**.

- **Conversation:** description Markdown with **Edit**/**Save**; merge box with mergeability state, method picker (merge, squash, rebase), optional commit title/message, **Merge**, **Update branch** when behind, **Enable/convert draft**, **Close**/**Reopen**; reviews list; **review threads** (file, line, comments) with **Resolve**/**Unresolve** and **Reply**; inline review comments with reply/edit/save/delete; general comments list; comment composer; pending review batch (count badge, remove pending comments) and review submission as **Comment**, **Approve** or **Request changes**.
- **Files changed:** per-file unified diffs. Choose **Comment** on a diff line to open the inline review form. Enter an optional **Start line** earlier than the selected line to comment on a range, write multi-line Markdown, and tick **Suggested change** to wrap the text in a suggestion block. Use **Add to review** to batch it in the pending review or **Post now** to send it immediately. The form shows the anchored file and line or range before posting.
- **Commits:** commit list with **Open** links.
- **Checks:** workflow runs for the PR with **Open run**, which jumps to the Actions run detail.

New pull request dialog: title, multi-line Markdown body composer (with preview, height controls and attachments like the new issue dialog), head branch, base branch (pickers when branches are loaded, manual text otherwise), draft checkbox, and template body when `.github/pull_request_template.md` exists.

## 9. Actions

- **Repository selection:** enter `owner/repo` and press **Load repo**, or pick a recent repository.
- **Filters:** workflow picker, status picker, branch filter text. Changing a filter reloads runs. **Refresh** reloads workflows and runs.
- **Workflows list:** name, path, state badge, **View runs**, and **Enable**/**Disable** toggle.
- **Runs list:** title, number, workflow, event, branch, status/conclusion badges, time. **Load more** paginates.
- **Run detail** (`Esc` closes): run info, **Cancel run** (confirmation), **Re-run jobs**, **Re-run failed jobs**, job list, step breakdown for the selected job and a monospaced log viewer (logs are clipped at 200,000 characters with a notice). Logs refresh automatically while a run is active (GitHub may not publish a log archive until a job finishes).
- **Workflow dispatch:** a workflow with `workflow_dispatch` shows **Run workflow**. The form reads its declared inputs from the workflow file (text, choice, boolean and environment), shows defaults and required markers, asks for the ref, and sends the inputs to GitHub.
- **Artifacts:** the run detail lists uploaded artifacts with size, creation and expiry time. **Download** saves the zip to a file you choose; expired artifacts are disabled.

## 10. Notifications

- **Refresh**, **Mark all read**, and filter tabs. The header shows the unread count.
- Each row: type icon, repository, title, reason and type badges, relative time and unread marker. Click a row to open the item (repo/issue/PR/discussion routing).
- Row actions: **Mark read** / **Mark unread**, **Unsubscribe**.
- Patchwork polls while signed in (Settings → Notifications sets the interval). New unread notifications raise a Windows toast when desktop notifications are enabled.

## 11. Search

- Type a query and press Enter or **Search**. Category buttons switch between repositories, code, issues and pull requests, users, and commits.
- Results are grouped by type and shown with real fields:
  - Repositories: owner avatar when loaded (otherwise a Font Awesome users icon, both 15 px like the old icon), name, description, language, stars; **Open** opens the repository screen.
  - Code: repository, path, text matches; opens in the browser.
  - Issues/PRs: repository#number, title, state; opens the issue/PR overlay.
  - Users: avatar initials, login; opens the profile screen.
  - Commits: repository, short SHA, message, date; opens in the browser.
- **Load more** fetches additional pages. **Search on GitHub** opens the same query in the browser.

## 12. Gists, Organisations and Profile

Open Gists and Organizations from the command palette (`Ctrl+K`). Open your own Profile from the account avatar in the top bar.

- **Gists:** list with description, Public/Secret badge, starred state, files, comments and update time. Detail view shows per-file panels (language, size, **Raw** link), **Star/Unstar**, **Edit**, **Open on GitHub**, **Delete** (confirmation), comment list and comment box. **New gist** creates a gist with any number of files.
- **Organisations:** select an organisation to load its members, teams (privacy, permission, counts) and repositories. Click a repository to open it; click a member to open their profile.
- **Profile:** real GitHub avatar (downloaded once and cached in memory; initials are shown while it loads or if the download fails), name, login, bio, company, location, links, join date, counts. If the user has a profile README (the public `{login}/{login}` repository), it is shown on the **Overview** tab and rendered as full Markdown. **Follow**/**Unfollow** calls the API (needs `user:follow` when following other users). Tabs: Overview (pinned or popular repositories, contribution calendar; a failed pinned or contribution request shows an error box), Repositories, Followers, Following. **Activity** opens your activity view.

## 13. Activity

Open Activity from the **Activity** button on your Profile (or from the command palette). Unified view with four sections:

- **Recent local commits** from the active workspace, with **Open** (opens local history at that commit) and a link to Workspace.
- **GitHub events** (received events with summary and repository link).
- **Assigned issues** and **Review requested** pull requests.
- Signed out: GitHub sections show a sign-in note; local commits still show.

## 14. Local Git

### Start

With no repository open, the Local screen offers **New repository** (initializes an empty local repository with a chosen default branch), **Add existing** (folder picker, discovers the Git root), **Clone repository**, and a list of saved repositories with **Open**, **Pin/Unpin**, **Remove**. Git repositories directly inside the GitHub folder are detected automatically and added to the list without changing the last-opened order; new ones are marked **found in your GitHub folder**. The folder defaults to `Documents\GitHub`; change it in Settings → Git by typing a path or choosing **Browse**, and reset it with **Use default folder**. Recent repositories show their name and full path. If a saved folder was moved or deleted, the row shows a **Missing** badge and explains that the path is gone; **Locate…** opens a folder picker, finds the Git root and updates the saved entry, while **Remove** removes only the list entry and never touches files. Opening a repository loads its real status. On later starts, Patchwork restores the last opened repository, or the Local list when none was opened.

### Repository header

A back icon with the tooltip **All repositories** (returns to the Local repository list, as does clicking **Local changes** in the sidebar while a repository is open), repository name, branch/detached/unpublished badges and a short-name repository switcher. The metadata line shows the path plus tracking, ahead/behind, no-branch or detached-commit details where they apply; the path clips before the state text on narrow windows. The sync row has **Fetch**, **Pull**, **Push** (or **Publish branch** when there is no upstream), **Force push** (with confirmation, uses `--force-with-lease`; hidden for unpublished or detached states) and a refresh icon with a tooltip. The shortcut row has **Explorer**, **Editor**, **Terminal**, **GitHub** (opens the repository screen) and **Browser**; **History** and **Compare** are in the sidebar. Banners show results, fetch summaries, and in-progress operations with **Continue**/**Abort** for merge, rebase, cherry-pick and revert. Git commands run hidden in the background; results and errors show inside Patchwork, so no console window opens. **Push** and **Publish branch** use chain pushing when an unpushed commit is giant: it changes 500 or more files, or more than 100 MiB (about 105 MB) of new file data. Patchwork uploads the changed files in bursts of at most 100 MiB (about 105 MB) each through a temporary branch named `patchwork-chain-…`, pushes the original commit to your branch, and deletes the temporary branch. The branch history keeps the one commit. A push with a giant commit reports the file count, size and number of bursts when it finishes. While a chain push runs, a slim progress bar under the top bar shows the stage, the current burst, the transferred size and the percentage on any screen; it clears when the push finishes or fails. **Force push**, tag pushes and any unpushed range that contains a merge commit (a non-linear history) use the normal single push. GitHub still rejects any single file larger than 100 MB, and the temporary branch may briefly start push workflows that run for all branches.

### Tabs

- **Changes:** diff panel (file chips, hunk view with add/remove/hunk colours); conflict section with **Use my version**, **Use incoming version**, **Mark resolved**; **Staged** and **Changes** lists with **Stage**, **Unstage**, **Discard** per file and **Stage all** / **Unstage all** / **Discard all**; click a file to view its diff. A file with both staged and unstaged edits appears in both lists. Each list (Conflicts, Staged and Changes) shows at most 10 files at first; **Load more (10 of N shown)** adds the next 10 files, and the button disappears when every file is shown. **Stage all** is disabled while another Git operation runs and asks you to resolve conflicted files first. **Discard** and **Discard all** reset only unstaged changes and keep staged changes. Commit box: summary, description, **Amend** checkbox, **Commit** (enabled when there is a summary and staged changes, or when amending) and **Undo last commit** (confirmation; resets the last commit with `--soft` and keeps its changes staged).
- **Branches:** merge-into-current field with **Merge** and **Rebase onto** buttons; **New branch**; local branches (Switch, Merge, Rename, Delete, Force delete, current and tracking badges); remote-tracking branches (checkout and merge). The dedicated **Branches** screen (section 25) adds relationship viewing, compare, upstream tracking, push/pull and filtering.
- **Stashes:** **Stash changes** (optionally including untracked files); per stash **View**, **Apply**, **Pop**, **Drop**. The dedicated **Stashes** screen (section 26) adds a custom stash message, timestamps, inline diffs and conflict guidance.
- **Remotes:** remote list with URL **Copy**, **Edit** and **Remove**, plus **Add remote**; tags section with **New tag**, actions on individual tags (copy, delete) and **Push all tags**.
- **Identity:** per-repository `user.name` and `user.email` form (**Save** writes local git config); saved global identity from Settings → Git is used for commits created in Patchwork when both name and email are set, without changing Git configuration.

## 15. History, blame and Compare

- **History** needs an open local repository. Left pane: commit search controls and commit list with an interactive graph (lanes, merge elbows, refs, short SHA, summary, author, time). Search by **commit message** (literal, case-insensitive), **author** (name or email), **From date** and **To date** (YYYY-MM-DD, ISO 8601 or relative values such as `2 weeks ago`) and an **All branches and tags** checkbox; **Search** runs `git log` with those filters and **Clear** resets them. Matching commits show their details, changed files and unified diffs on the right. Without filters, **Load more** fetches older commits up to 2,000.
- Right pane: full SHA with **Copy**, message/body, refs, author/committer/parent metadata, **Open on GitHub**, **Close**, changed files with selectable rows, unified diff, **Cherry-pick** and **Revert** (apply the selected commit to the current local repository), **Blame this file** (runs real `git blame`; table with line number, short SHA, author, time and content, capped at 4,000 lines with a notice), and file history when present.
- **Compare:** choose **base** and **head** branches, **Swap**, **Compare**, and toggle **Unified** or **Side-by-side**. Results show ahead/behind/commit/file badges, totals, a commits list and a file list. The selected file is shown as a unified diff or a side-by-side diff with old/new line numbers. Clicking a commit opens it in the browser.

## 16. Workspaces

- **New workspace**, **Rename**, **Delete** (confirmation) and **Switch** between workspaces.
- The active workspace lists its repositories with live status (branch, upstream, ahead/behind, operation, clean/changed) and actions **Open**, **Terminal**, **History**, **Compare**, **Remove**.
- **Add repository** picks a local repository and adds it to the active workspace.
- **Batch actions:** **Fetch all**, **Pull all**, **Run command** (runs the saved workspace command in every repository), **Open all in editor** and **Open all in terminal**. Results are shown in a batch summary.
- Workspace settings: shell override, editor override, the saved batch command and **Save settings**. **Restore workspace on startup** is saved, but Patchwork currently restores the last active workspace and repository regardless of this toggle.

## 17. Terminal

- **New terminal** (or `Ctrl+Shift+T`) starts the configured shell in the active repository folder (or the last working folder). **All shells** lists shells found on this machine (PowerShell 7, Windows PowerShell, Command Prompt, Git Bash) and starts the selected one.
- Session tabs show title, folder and an "(exited)" marker. Click to select, **×** to close.
- The canvas renders the live VT100 screen with real colours (default, 16 ANSI, 256-colour, RGB), inverse video and a cursor block. Clicking the canvas or pressing **Focus** sends keyboard input to the session; **Release keyboard** (`Ctrl+Shift+Escape`) stops that.
- Status bar: Running/Exited badge, shell label, cols × rows, cursor position, **Copy screen**, **Copy selection** (when rows are selected), **Clear selection**, **Close session** (when exited).
- **Search scrollback:** opens the search bar (or `Ctrl+Shift+F`); results list line numbers and text, **Previous**/**Next** move through matches and each match has **Copy**. The terminal draws with the font size from Settings → Terminal.
- **Selection:** click one terminal row, then another row to select the line range, then choose **Copy selection**.
- Output history keeps plain-text rows as lines scroll off the screen; there is no mouse-wheel scrollback and bold/italic styling is not drawn.

## 18. Ports and tunnels

Open **Ports & tunnels** in the sidebar.

- **Open ports:** a table of local TCP listeners (port, address, process, PID) from `netstat` and `tasklist`. By default the **Developer ports** filter shows only development tools (for example node, python, cargo, dotnet, vite, docker, cloudflared, code) and ports owned by managed jobs or shared tunnels; Windows services and apps such as svchost or Spotify are hidden. The bar above the table shows how many ports are shown and hidden. Choose **All ports** to see every listener with Dev, App or System badges; choose **Developer ports** to hide app and service ports again. While this screen is open, the list refreshes automatically every few seconds; **Refresh ports** scans immediately. **Open** opens `http://127.0.0.1:<port>` in the browser. **Share** exposes that local port to the public internet: because anyone with the URL can reach it, Share takes two clicks (**Share**, then **Confirm public share**; **Cancel** aborts). Share is disabled while cloudflared has not been found.
- **Command folder:** the **Command folder** section at the top of Ports & tunnels shows where commands and presets run and has a **Change folder…** button. By default the folder is the current local repository (Local changes) or the first repository in the workspace. Press **Change folder…** to choose any folder with the Windows folder picker; this works even when no repository is open. When a folder is chosen, the label changes to "Commands run in this folder:" and **Use repository folder** (or **Clear folder** when there is no repository folder) returns to the default. Running jobs keep the folder they started in.
- **Quick commands:** commands run in the Command folder shown above. Type any command and press **Run** (or Enter), or click a preset: `npm run dev`, `Python :8000` (`python -m http.server 8000`), `Python :3000`, `Vite` (`npx vite`), `pnpm dev`, `yarn dev`, `cargo run`.
- **Managed processes:** every job shows its name, command, folder, status badge and detected port. **Output** expands the captured stdout/stderr (with **Copy**); **Stop** kills the whole process tree; **Remove** removes a finished job; **Clear finished** removes all finished jobs. Patchwork matches a port by the job process itself, by a port named in the command line (for example `8000` or `--port 3000`), or by a newly opened listener while the job waits for a port.
- **Cloudflare tunnels:** enter a local port and press **Start quick tunnel**. Patchwork runs `cloudflared tunnel --no-autoupdate --url http://127.0.0.1:<port>`, shows the state (Starting, Running, Stopped, Failed), and shows the public `https://….trycloudflare.com` URL with **Copy** and **Open** as soon as Cloudflare assigns it. **Log** shows the cloudflared output; **Stop** ends the tunnel; **Remove** removes a stopped tunnel.
- **cloudflared:** Patchwork looks for `cloudflared.exe` on `PATH` and in the usual install folders. Install it with `winget install Cloudflare.cloudflared`, or enter the full path to `cloudflared.exe` in the cloudflared section and press **Save**. **Detect again** re-runs detection. **Share** and **Start quick tunnel** stay disabled until cloudflared is found.
- Quick tunnels are temporary and need no Cloudflare account. Windows only.
- When Patchwork closes, it stops every managed process and every tunnel it started, so dev servers and cloudflared do not keep running in the background.

## 19. Editor

- **Open file** opens a local file picker; Ctrl+S saves, **Save all** saves every open file, Ctrl+F opens find/replace, **Go to line** jumps to a line, **Reload** reloads from disk.
- Left panel: open files with dirty markers and close buttons (closing a dirty file asks for confirmation).
- Main area: file tabs, status badges (Saved, Unsaved, Saving, Loading), an **Unsaved changes** badge when the active file has unsaved edits, remote target banner when the file came from GitHub (owner/repo, branch, path, commit message used on save), find/replace bar with match count, matching line numbers and previews, **Replace all**, **Done**; the **Go to line** bar has a line number field, **Go** and **Done**.
- Editing uses a real text editor bound to the file. Its font size, tab size (Tab inserts that many spaces), word wrap and preview line numbers follow Settings → Editor. Beside it is a read-only syntect-highlighted or Markdown preview (capped at 600 lines / 200 KB with a notice). For Markdown files the **Markdown preview** button switches the right pane between rendered Markdown and syntax-highlighted source (**Source preview**).
- **Save all** saves every changed file, local or remote. Save results are matched to each tab, so edits made while a save is in flight stay correctly marked as unsaved or saved.
- Files opened from GitHub (for example from the remote file overlay's **Edit**) save back with `PUT /contents`. Local files save to disk.
- Status bar: language, line and character counts, modified state, source badge, saving indicator.

## 20. Settings

| Section | Contents |
|---|---|
| Appearance | Theme cards (Patchwork Dark, Midnight, Graphite, Patchwork Light, System) and accent swatches (Mint and four others). |
| Layout | Sidebar visibility toggle and width stepper. |
| Editor | Font size, tab size, word wrap, preview line numbers; all apply in the editor. |
| Git | Default branch, pull strategy, merge method, confirm-on-discard, GitHub folder (editable path with **Browse** and **Use default folder**, default `Documents\GitHub`), external editor quick picks and command, saved Git identity name and email (used for commits created in Patchwork when both are set). |
| Terminal | Shell picker (detected shells) plus resolved shell line; terminal font size (applied to the terminal canvas). |
| Notifications | Desktop notifications toggle, notification poll interval, auto-fetch interval. |
| Behaviour | Restore last screen; restore workspace (saved, but startup currently always restores the last active workspace and repository). |
| Shortcuts | Per-action binding chips with **Change**, **Cancel** (while capturing), **Reset**; capture banner and error line. |
| Accounts | Saved accounts with scopes, **Switch**, **Sign out** confirmation, account error notice, GitHub sign-in app (optional client ID override for the built-in OAuth App). |
| Updates | Update repository (`owner/repo`), **Check**, **Update and restart** (downloads, installs in place, restarts), **Open release**, notes, asset check, last-checked time. Background checks run once after startup and then every 24 hours by default. |
| About | Version, licence (AGPL-3.0), docs/source links, data folder with **Copy path** and **Open folder**, database path, HTTP cache count and **Clear cache**, live diagnostics text with **Copy**. |

## 21. Updates

- **Background check:** Patchwork checks the configured update repository once after startup and then every 24 hours (default `Plutonium-Workshop/patchwork`). When a newer version exists, an update button appears in the title bar; click it to open Settings → Updates and install.
- **Settings → Updates → Check** asks the GitHub Releases API for the configured repository immediately. If a newer version exists, release notes and an **Update and restart** button appear.
- **Update and restart** asks for confirmation. After you confirm, Patchwork downloads the release package to `%LOCALAPPDATA%\Patchwork\updates` and checks that it is a real Windows installer (`.exe` or `.msi`). An invalid download is deleted and shown as a download error, so the app does not close. For a valid download, Patchwork closes terminals and managed processes, starts a hidden PowerShell helper and exits. The helper holds a lock file while it works, waits for Patchwork to close, runs the installer silently (Inno Setup `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CLOSEAPPLICATIONS`, or `msiexec /qn /norestart` for an `.msi`), chooses the install folder whose uninstall entry matches the new version, starts Patchwork again, and removes the installer and helper. The helper log is `%LOCALAPPDATA%\Patchwork\updates\last-update.log`.
- Save your work before confirming: Patchwork closes and restarts. If the helper cannot start, the downloaded package is deleted and **Update and restart** downloads it again. If the installer fails, a **Patchwork update failed** dialog appears; click OK and Patchwork starts again in the current version. The launch error or installer exit code is in `last-update.log`. Old update packages are removed on the next start, unless the helper is still active.
- **Updating from v0.1.2 or v0.1.3:** those versions cannot update themselves because they download release metadata instead of the installer. Install the v0.1.4 installer manually once from the release page. After that, **Update and restart** works for later releases.

## 22. Deep links and single instance

Patchwork registers the `patchwork://` protocol under `HKCU` for the current executable at start-up. Supported links (see `parse_deep_link` in `src/windows.rs`):

| Link | Result |
|---|---|
| `patchwork://repo/owner/name` | Opens the repository screen |
| `patchwork://issue/owner/repo/42` | Opens the issue overlay |
| `patchwork://pr/owner/repo/7` (or `/pull/`) | Opens the pull request overlay |
| `patchwork://clone?url=https%3A%2F%2Fgithub.com%2Facme%2Fapp.git` | Opens the clone dialog with the URL |
| `patchwork://settings` | Opens Settings |
| `focus` (hand-off argument, not a URL) | Brings the running window to the front |

Only one instance runs. A second launch writes its link to the inbox file; the running instance reads and clears it within one tick.

## 23. Data locations

| Item | Location |
|---|---|
| Data folder | `%LOCALAPPDATA%\Patchwork` |
| Database (settings, accounts metadata, cache, recents, workspaces, local repo list, notification baseline) | `%LOCALAPPDATA%\Patchwork\patchwork.db` |
| Deep-link inbox | `%LOCALAPPDATA%\Patchwork\deeplink.txt` |
| Credentials | Windows Credential Manager: service `Patchwork.GitHub` for GitHub tokens and `Patchwork.Cloudflare` for Cloudflare API tokens (only metadata is in the database) |
| Git command history and Cloudflare metadata | Tables `git_command_history` and `cloudflare_credentials` in `patchwork.db`; custom local templates are stored in `local_templates` |

Repositories are cloned to the folder in Settings → Git (default under your user profile) unless you choose another folder in the clone dialog.

## 25. Branch manager

Open **Branches** in the sidebar (or `Ctrl+Shift+2`). It needs an open local repository.

- **Current branch:** branch name, short SHA, upstream, ahead/behind badges and actions **Pull**, **Push** (or **Publish branch** when there is no upstream) and **Set upstream…** (when no upstream is set).
- **Branch relationships:** a visual local branch → tracked upstream row for each branch, coloured as current when selected, with upstream branch chips and ↑ ahead / ↓ behind counts (or an **in sync** badge, or **not tracking a remote** with **Set upstream**).
- **Local branches:** filter by name, upstream or SHA; **New branch** is in the page header; per branch **Switch**, **Push**, **Compare** (against the current branch), **Track/Upstream**, **Rename**, **Merge** and **Delete**. Delete refuses unmerged branches; **Force delete** asks for confirmation and can discard unmerged commits. The current branch cannot be deleted.
- **Set upstream:** choose a remote-tracking branch from the loaded remote refs, then **Save upstream** (runs `git branch --set-upstream-to`).
- **Remote-tracking branches:** **Checkout** (creates and switches to a local tracking branch), **Merge into current**, **Compare** when a matching local branch exists, copy name and **Delete ref** (removes only the local remote-tracking reference, not the branch on the server). Fetch first to refresh remote branches.

## 26. Stash manager

Open **Stashes** in the sidebar (or `Ctrl+Shift+3`).

- **Stash current changes:** optional custom message and **Include untracked files** checkbox; creates a stash without committing. The working tree status is shown above.
- **Stash entries:** selector (`stash@{0}`), short SHA, relative time and full message. Actions: **View diff** (shows the stash diff inline), **Apply** (restores and keeps the entry), **Pop** (restores and removes on success) and **Drop** (confirmation).
- **Conflicts:** Git reports conflicts, leaves the stash in the list, marks conflicted files in Local changes, and the screen shows a conflict banner with **Open Local changes**. Resolve and stage the files, then apply or pop again.

## 27. Git command history

Open **Command history** under Tools (or search the palette). Every Git operation performed through Patchwork records its command name, redacted invocation, safe arguments, repository name and path, timestamp, success/failed state and output. Tokens, URL credentials, query secrets and sensitive argument values are redacted before saving. Search by command, repository, path or output, filter **All** / **Succeeded** / **Failed**, select a row to inspect and copy its output, refresh, or **Clear history** (confirmation). The history is stored locally in `patchwork.db` and never sent anywhere.

## 28. Repository templates

Open **Templates** in the sidebar under GitHub (or `Ctrl+Shift+4`). Two tabs:

- **GitHub templates:** search template repositories (default `template:true stars:>50`, or your own query such as `template:true language:rust`). Each result shows owner/name, description, language, stars and a **Use template** form: repository name, owner (your account or an organisation you can create in), description, private and include-all-branches options. **Create from template** uses GitHub's generate-from-template API and opens the new repository.
- **Local project templates:** built-in templates (for example Rust CLI, Python app, static web, Node CLI, empty project) and custom templates you define. Choose project name, parent folder, description, license (None, MIT, Apache-2.0), initialize Git and optional extra files. **Create project** writes real files (README, `.gitignore`, LICENSE where selected), optionally runs `git init` and can open the project. Custom templates can be created, edited and deleted with confirmation.

## 29. Cloudflare manager

Open **Cloudflare** under Tools in the sidebar (or `Ctrl+Shift+9`). The screen is a native Patchwork workspace, not an embedded browser, and uses only official Cloudflare API endpoints. Tabs: **Overview**, **Domains & DNS**, **Workers**, **Pages**, **Tunnels**, **Analytics** and **Accounts & tokens**.

- **Accounts and tokens:** connect an account with a Cloudflare API token (masked field) and an optional connection label. Tokens are stored only in Windows Credential Manager (service `Patchwork.Cloudflare`); the database stores account metadata and the active connection. Multiple accounts are supported: switch connections from the header or Accounts & tokens, and disconnect with confirmation (deletes the stored credential). The Accounts & tokens tab lists the exact least-privilege token permissions needed (Account Settings: Read, Zone: Read, DNS: Edit, Workers Scripts: Read with Edit to delete, Cloudflare Pages: Read with Edit to manage, Cloudflare Tunnel: Read with Edit to delete, and Analytics: Read for zone analytics) and explains what each unlocks. Authentication and permission errors are shown with guidance; tokens never appear in logs, history, UI output, repository files or telemetry.
- **Overview:** active account, connection status, account details and a zone/domain overview with status, plan and counts. Refresh reloads live data.
- **Domains & DNS:** list and search zones, select a zone, view DNS records with type, name, content, proxied/cloud badge, TTL and priority. Create, edit and delete records with confirmation; supported common types include A, AAAA, CNAME, TXT, MX, NS, SRV, CAA and more; proxy status can be toggled where the record type supports it; TTL offers Auto and common values. Filter records by name/content/type. **Import** accepts BIND zone files, CSV and JSON, shows a preview of valid records with warnings, and creates new records without changing existing ones. **Export** writes a BIND zone file (copy or save as `.txt`/`.zone`); proxied records carry a `; proxied` comment so they import again. Tick records for bulk actions: **Proxy on**, **Proxy off** and **Delete selected** (confirmation), plus **Select all shown**.
- **Workers:** deployed Worker scripts with deployment information and details; delete Worker with confirmation where supported, and refresh. Errors explain missing Workers permissions.
- **Pages:** Pages projects with project details, deployment status and history, links to deployed sites, **Rollback** to an earlier deployment (confirmation), and delete project with confirmation where supported by the API.
- **Tunnels:** Cloudflare Tunnels with status, tunnel ID, connections and configuration information when the API returns it; delete tunnel with confirmation where supported. The **Routes overview** lists ingress hostnames, paths and services for every tunnel (and catch-all rules), with **Refresh routes**.
- **Analytics:** domain analytics charts (request counts, bandwidth, cache hits, threats and daily trends from the GraphQL `httpRequests1dGroups` zone dataset) plus an **All domains (account summary)** choice that queries every zone in the account and sums the returned daily points; readable bar charts, time-range filters (7, 14, 30 and 90 days), and clear empty/error states. All values come from Cloudflare; if a zone query fails the error is shown instead of partial totals.

Cloudflare features require a verified account and a token with sufficient permissions. Patchwork never asks for your Global API Key or account password.

## 30. Known limitations

These are real limits of GitHub's platform or of the current code. See [IMPLEMENTATION_TRACKER.md](IMPLEMENTATION_TRACKER.md#genuine-api-and-platform-limitations) and [GITHUB_API.md](GITHUB_API.md) for details.

- **v0.1.5 verification:** the branch manager, stash manager, release assets and generated notes, repository templates, Git command history, commit search, clone progress, expanded shortcuts, recent-repository recovery and Cloudflare manager compile and pass their unit tests. Their screens were not inspected on screen in this session, and live GitHub/Cloudflare write operations (including template generation, release asset upload/download, release-note generation and all Cloudflare API calls) were not run against live accounts. Errors are shown in the UI and toasts.
- **Cloudflare tokens and permissions:** data depends on the permissions of your API token. Missing permissions appear as guided errors; some operations (delete Worker/Pages project/Tunnel) need the Edit variant of the matching permission. Cloudflare analytics charts show only what the GraphQL analytics API returns for the selected account or zone and time range.
- **Release asset upload/download** buffers the asset in memory and is limited to 500 MiB (uploads reject larger files before reading; downloads reject larger assets from their release metadata and the HTTP client refuses responses above 512 MiB). Larger assets must be uploaded or downloaded outside Patchwork. Release-note generation needs a tag name and push access to the repository.
- **Partly verified live:** read-only GitHub data loaded in a signed-in session (account avatar and repository list). Write actions and most other GitHub flows were not run against a live account during this build. Treat them as untested and report errors.
- **Partly reviewed on screen:** the Settings, Ports & tunnels, Repositories screens, the command palette and a modal were viewed in a running debug build before the latest changes. The in-place update flow, the Ports folder picker and the port filter were not viewed on screen. Most other screens were not inspected on screen.
- **v1.2.0 UI declutter partly reviewed on screen:** the compact top bar, sidebar, status bar, Dashboard, Local repository list and repository Changes view, Branches, Stashes, Settings, Workspace, Editor and command palette were viewed in a debug build at 1440×930 in the Midnight theme. Remote repository headers, Repositories cards, Notifications, Issues, Pull requests, Cloudflare, Social, Templates, Activity, History, Compare, the welcome tour, hover tooltips, light themes and the minimum 1040×660 window with a wide sidebar were not re-viewed on screen after this change. Separately, the v1.1.0 Font Awesome sidebar icons, owner avatars, guest card, **Sign in** controls, top-bar tooltips and welcome tour were not viewed on screen in that earlier session.
- **v1.3.0 partly reviewed on screen:** the compact sidebar, hub tab strip, quick open with a focused search box, Dashboard brand wordmark and terminal were viewed in a debug build at 1440×930 in the Midnight theme; typing `echo hello` with Space and Enter showed the correct output. The Markdown composer, PR review controls, Actions dispatch/artifacts, Projects editing, Cloudflare import/export/rollback/routes, workspace batch results, editor preview/go-to-line/save all, new Local Git dialogs, clone options and update button were not viewed on screen, and live GitHub, Cloudflare and update-install actions were not run.
- **v1.4.0 sign-in and GitHub folder partly reviewed:** a live `POST /login/device/code` request with the built-in client ID returned a user code and `https://github.com/login/device`, but the code was not approved and no full sign-in was completed. The new sign-in screen and the Settings → Git GitHub folder field were not viewed on screen; check them in a debug build (button layout in dark and light themes, device-code state, token panel, typing a folder path, Browse, Use default folder).
- **v1.4.1 chain push and list paging not viewed on screen:** chain pushing, the 10-file lists and **Load more** compile and pass unit tests against temporary local repositories and bare remotes, but they were not viewed on screen or run against GitHub. Chain pushes upload through a temporary `patchwork-chain-…` branch that is deleted at the end, so branch rules or workflows that react to new branches can affect or see it; a single file larger than 100 MB is still rejected by GitHub, and histories with a merge commit in the unpushed range use a normal push. Check the Changes tab with more than 10 changed files and a giant push before relying on them.
- **v1.4.2 Home resume card, VS Code offer and chain push progress not viewed on screen:** the **Where you left off** card, VS Code detection and the chain push progress bar compile and pass unit tests, but they were not viewed on screen, and opening a repository in an installed VS Code was not run. Check the Home card with and without VS Code installed and watch a giant push's progress bar before relying on them.
- **Markdown** rendering covers headings, paragraphs, fenced code blocks with a language label and **Copy** button, ordered/unordered/task lists with indentation, block quotes, tables, horizontal rules, clickable inline formatting (bold, italic, strikethrough, inline code, links, bare URLs, autolinks), relative link resolution and downloaded public images and SVG badges in repository READMEs. Image loads are public only (no GitHub token), capped at 8 MB, and failed loads show a reason. Inline images do not float around text. A small HTML subset (`<br>`, `<img>`, `<a href>`, `<summary>`/`<details>` and stripped other tags) is handled; there is no full HTML rendering, no KaTeX and no Mermaid.
- **Single-line fields:** the new issue dialog, new pull request dialog and PR inline review form are multi-line, with Markdown preview where offered. Older inline edit fields (issue/PR/release body edits), issue/general comment boxes and prompt values still store single-line strings; the newline key cannot be typed there. Multi-line content works in the integrated editor, composer dialogs and local files.
- **Remote quick edit** is single-line and therefore lossy for multi-line files. Edit the repository locally for real multi-line changes.
- **PR inline review comments** anchor to diff lines from the loaded patch, either a single line or a range with an earlier start line; a missing or invalid start line falls back to a single line. **Add to review** batches comments into the pending review, while **Post now** sends the comment immediately. These flows were not run against a live pull request.
- **Issues/PR templates:** templates are read through the REST contents API.
- **Trending** has no official GitHub API; the landing-page Dashboard does not show it, and Repositories → Explore uses the repository Search API with your explicit query.
- **Blame** runs locally with `git blame`; the GitHub web blame view has no API.
- **Wiki content** cannot be edited or read as pages through a supported API.
- **Packages and Codespaces** have REST client methods but no screen.
- **Terminal:** search covers scrollback and visible rows with **Previous**/**Next** and per-match **Copy**; click one row then another to select a range for **Copy selection**. History is plain text rows without mouse-wheel scrolling, there is no per-cell bold/italic, and the font size from Settings → Terminal applies to the canvas.
- **Local Git flows:** **New repository**, **Add remote**/**Edit remote**, **New tag**, **Undo last commit**, **Rebase onto**, and **Cherry-pick**/**Revert** in History are available with **Continue**/**Abort** banner actions. Unit tests cover init, tags, remotes, identity overrides, undo-last-commit and merge conflict resolution; the new rebase, cherry-pick and revert start buttons and their conflict continue/abort flows were not exercised live.
- **Settings:** editor tab size/word wrap/preview line numbers, terminal font size, global Git identity and workspace shell/editor overrides are applied. **Restore workspace on startup** is saved but still does not control startup: Patchwork always restores the last active workspace and last opened repository.
- **Quick open (`Ctrl+P`)** shows only repositories, local repositories, branches and settings sections; use the full command palette (`Ctrl+K`) for other commands and screens.
- **Updater:** background checks run once after startup and then every 24 hours by default. The downloaded installer runs silently and restarts Patchwork. The helper-driven in-place install and restart has not been run end to end in this environment; v0.1.2 and v0.1.3 users must install v0.1.4 manually once.
