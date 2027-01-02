# Patchwork — GitHub API Notes

This document describes how Patchwork talks to GitHub, which permissions it needs, and where GitHub's platform sets real limits. It reflects the code in `src/github/`, `src/auth/` and `src/update/`. Feature status is in [IMPLEMENTATION_TRACKER.md](IMPLEMENTATION_TRACKER.md).

> **Verification status:** every call below is implemented against the documented GitHub REST and GraphQL APIs and compiles, but no request was executed against a live GitHub account during this build. The first live use of each screen is unverified.

## 1. Authentication

| | Sign in with GitHub (OAuth Device Flow) | Personal access token |
|---|---|---|
| Entry | Login screen, **Sign in with GitHub** button (saved override, built-in OAuth App client ID, or typed client ID) | Login screen, **Use a personal access token instead** |
| Flow | `POST https://github.com/login/device/code` with `client_id` and `scope`; Patchwork copies the user code to the clipboard and opens the verification page; Patchwork polls `POST https://github.com/login/oauth/access_token` with `grant_type=urn:ietf:params:oauth:grant-type:device_code` | Token is verified with `GET /user`; granted scopes are read from `X-OAuth-Scopes` |
| Stored token | Windows Credential Manager (`Patchwork.GitHub`, target `account-<user id>`) | same |
| Expiry | Non-expiring OAuth App user tokens; a revoked token returns `401`, which marks the session as expired and shows a re-sign-in banner. Token refresh is **not available** for OAuth Apps (no refresh token), so there is nothing to refresh | Non-expiring classic PAT unless GitHub expires it; `401` marks the session as expired and shows a re-sign-in banner |

### Scopes

Both sign-in methods request: `repo read:org gist notifications workflow read:user user:email` (`src/auth/mod.rs`, `SCOPES`). The login screen recommends the same list for classic PATs.

| Scope | Needed for |
|---|---|
| `repo` | Private repositories, contents, commits, issues, pull requests, releases, Actions, collaborators, webhooks, deploy keys, repository secrets/variables, starring, watching, forking, transfer, archive, delete (deleting a repo needs `delete_repo` on classic PATs) |
| `read:org` | Organisation list, members, teams (`read:org`; team create/delete calls additionally need org owner rights and `admin:org` for write operations) |
| `gist` | Gists: list, create, edit, delete, star, comments |
| `notifications` | Notification threads, mark read/unread, thread subscription |
| `workflow` | Workflow runs, jobs, logs, cancel, re-run, enable/disable, workflow dispatch |
| `read:user`, `user:email` | Reading the full user profile (requested by Device Flow and recommended for classic PATs) |
| `user:follow` | Follow / unfollow other users (PAT only; not in the Device Flow scope list) |
| `admin:repo_hook` | Repository webhooks (classic PAT; fine-grained tokens need "Webhooks" repository permission) |
| `admin:public_key` | Deploy keys |
| `read:packages` / `write:packages` | Package calls exist in the client but have no UI |

Fine-grained PATs work for most calls when granted the matching repository permissions. Permission failures come back as `403` and are shown with GitHub's message.

## 2. REST client

`GitHub` (`src/github/mod.rs`) wraps `reqwest` with:

- Base URL `https://api.github.com`, headers `Authorization: Bearer <token>`, `Accept: application/vnd.github+json`, `X-GitHub-Api-Version: 2022-11-28` and a `User-Agent`.
- Typed errors (`ApiError`) with status code, GitHub message and rate-limit hints.
- Rate-limit tracking from `X-RateLimit-Limit`, `X-RateLimit-Remaining`, `X-RateLimit-Reset`, `X-RateLimit-Resource` on every response (`note_rate`, `current_rate`), shown in the status bar. GraphQL quota is read separately through `rateLimit` when needed.
- Pagination: REST `Link` header parsing (`next_page_from_link`, unit-tested: `link_header_next_page`), plus `Page<T>` results; screens expose **Load more**.
- ETag caching for JSON `GET` requests when a database is attached: cached body and ETag live in the `http_cache` table. A conditional request is sent with `If-None-Match`; `304` returns the cached body. Responses without an ETag still fall back to cache when a network error occurs. Raw bytes, diffs and text-match responses skip the cache.
- `401` sets a global "auth expired" flag (banner + `ApiError::AuthExpired`); `403` with rate-limit headers or body text maps to a rate-limit error with reset minutes; `404` and `422` messages are mapped to actionable text (`ApiError::user_message`).

### Endpoints used per area

| Area | Method (`src/github/rest_*.rs`) | REST endpoints |
|---|---|---|
| User | `current_user`, `user` | `GET /user`, `GET /users/{login}` |
| Repositories | `user_repos`, `my_repos`, `org_repos`, `starred_repos`, `create_repo`, `update_repo`, `delete_repo`, `fork_repo`, `star_repo`, `unstar_repo`, `is_starred`, `subscription`, `set_subscription`, `delete_subscription`, `set_topics`, `collaborators`, `add_collaborator`, `remove_collaborator`, `transfer_repo`, `archive_repo`, `contributors`, `languages`, `generate_repo_from_template` | `/user/repos`, `/users/{u}/repos`, `/orgs/{org}/repos`, `/user/starred`, `/repos/{o}/{r}`, `.../forks`, `.../stargazers`, `.../subscription`, `.../topics`, `.../collaborators`, `.../transfer`, `.../contributors`, `.../languages`, `POST /repos/{template_owner}/{template_repo}/generate` |
| Contents | `contents`, `content_file`, `readme`, `raw_content`, `put_file`, `delete_file`, `tree` | `/repos/{o}/{r}/contents/{path}`, `/readme`, `/git/trees/{sha}?recursive=1` |
| Commits | `commits`, `commit`, `compare` | `/repos/{o}/{r}/commits`, `/commits/{sha}`, `/compare/{base}...{head}` |
| Branches / tags / releases | `branches`, `branch`, `create_branch`, `delete_branch`, `rename_branch`, `tags`, `create_tag_ref`, `delete_tag_ref`, `releases`, `create_release`, `update_release`, `delete_release`, `generate_release_notes`, `upload_release_asset`, `delete_release_asset`, `download_release_asset` | `/repos/{o}/{r}/branches`, `/git/refs`, `/git/refs/heads/{b}`, `/repos/{o}/{r}/tags`, `/releases`, `/releases/generate-notes`, `/releases/{id}/assets` |
| Issues | `issues`, `issue`, `create_issue`, `update_issue`, `issue_comments`, `create_issue_comment`, `update_issue_comment`, `delete_issue_comment`, `issue_timeline`, `labels`, `create_label`, `delete_label`, `milestones`, `create_milestone`, `update_milestone`, `delete_milestone`, `issue_reactions`, `add_issue_reaction`, `delete_issue_reaction` | `/repos/{o}/{r}/issues`, `/issues/{n}`, `/issues/comments`, `/issues/{n}/timeline`, `/labels`, `/milestones`, `/reactions` |
| Pull requests | `pulls`, `pull`, `create_pull`, `update_pull`, `pull_files`, `pull_commits`, `pull_reviews`, `create_review`, `dismiss_review`, `pull_review_comments`, `create_review_comment`, `reply_review_comment`, `update_review_comment`, `delete_review_comment`, `merge_pull`, `update_pull_branch`, `pull_request_workflow_runs` | `/repos/{o}/{r}/pulls`, `/pulls/{n}`, `/files`, `/commits`, `/reviews`, `/comments`, `/merge`, `/update-branch` |
| Actions | `workflows`, `workflow_runs`, `workflow_run`, `workflow_run_jobs`, `job_logs`, `cancel_workflow_run`, `rerun_workflow_run`, `rerun_failed_jobs`, `enable_workflow`, `disable_workflow`, `dispatch_workflow`, `workflow_dispatch_inputs`, `workflow_dispatch_setup`, `workflow_run_artifacts`, `download_artifact` | `/repos/{o}/{r}/actions/workflows`, `/actions/runs`, `/actions/runs/{id}`, `/jobs`, `/jobs/{id}/logs`, `/cancel`, `/rerun`, `/rerun-failed-jobs`, `/enable`, `/disable`, `/dispatches`, `/actions/runs/{id}/artifacts`, `/actions/artifacts/{id}/zip` |
| Notifications | `notifications`, `notification_thread`, `mark_thread_read`, `mark_thread_unread`, `mark_all_notifications_read`, `thread_subscription`, `set_thread_subscription` | `/notifications`, `/notifications/threads/{id}`, `.../subscription`, `PUT /notifications` |
| Search | `search_repos`, `search_issues`, `search_users`, `search_commits`, `search_code` | `GET /search/repositories`, `/search/issues`, `/search/users`, `/search/commits`, `/search/code` (template search uses `/search/repositories?q=template:true ...`) |
| Gists | `gists`, `gist`, `create_gist`, `update_gist`, `delete_gist`, `star_gist`, `unstar_gist`, `is_gist_starred`, `gist_comments`, `create_gist_comment` | `/gists`, `/gists/{id}`, `/gists/{id}/star`, `/gists/{id}/comments` |
| Social | `followers`, `following`, `is_following`, `follow`, `unfollow`, `received_events`, `user_orgs`, `org`, `org_members`, `org_teams`, `create_team`, `delete_team` | `/users/{u}/followers`, `/following`, `/user/following/{u}`, `/users/{u}/events`, `/users/{u}/orgs`, `/orgs/{org}`, `/members`, `/teams` |
| Repository admin | `webhooks`, `create_webhook`, `update_webhook`, `delete_webhook`, `ping_webhook`, `deploy_keys`, `add_deploy_key`, `delete_deploy_key`, `actions_secrets`, `put_actions_secret`, `delete_actions_secret`, `actions_variables`, `create_actions_variable`, `update_actions_variable`, `delete_actions_variable` | `/hooks`, `/keys`, `/actions/secrets`, `/actions/variables` |
| Packages / Codespaces (client only, no UI) | `user_packages`, `package_versions`, `delete_package_version`, `codespaces`, `start_codespace`, `stop_codespace`, `delete_codespace` | `/user/packages`, `/user/codespaces` and related |

Secrets and variables are encrypted with GitHub's sealed box: the repository public key is fetched from `GET /repos/{o}/{r}/actions/secrets/public-key` and the value is sealed with libsodium-compatible `crypto_box` (`src/github/sealed_box.rs`; round-trip and bad-key rejection are unit-tested).

## 3. GraphQL usage

`src/github/graphql.rs` posts to `POST https://api.github.com/graphql` with the bearer token. Used for:

| Feature | Query or mutation |
|---|---|
| Pinned repositories | `user(login) { pinnedItems }` |
| Contribution calendar | `user(login) { contributionsCollection { contributionCalendar { weeks { contributionDays } } } }` |
| Projects V2 | `repository(owner, name) { projectsV2 { nodes { ... items, fieldValues } } }` |
| Edit Projects V2 items | `addProjectV2ItemById` and `updateProjectV2ItemFieldValue` mutations (add item, move status and edit field values) |
| PR review threads | `pullRequest { reviewThreads { nodes { id isResolved comments ... } } }` |
| Resolve / unresolve review thread | `resolveReviewThread` / `unresolveReviewThread` mutations |
| Convert PR to draft / mark ready | `convertPullRequestToDraft` / `markPullRequestReadyForReview` mutations |
| GraphQL rate limit | `rateLimit { limit remaining resetAt cost }` |

GraphQL errors are converted to `ApiError` with the first GraphQL error message; `errors[].type == "RATE_LIMITED"` maps to the rate-limit error.

## 4. Genuine API limitations

1. **Trending repositories:** GitHub has no official trending API. The landing-page Dashboard does not show trending; Repositories → Explore uses the repository Search API with your explicit query and labels it as search.
2. **Blame:** GitHub does not expose web blame through REST or GraphQL. Blame exists in Patchwork only for local repositories via `git blame` (History screen).
3. **Wikis:** GitHub has no REST or GraphQL API to read or edit wiki pages. Only the repository `has_wiki` flag is shown and editable. Wiki page editing is BLOCKED, not faked.
4. **Notification delivery:** user notification inboxes have no webhook or streaming API. Patchwork polls `/notifications` (interval set in Settings → Notifications) while signed in, keeps the last unread IDs in the `alerts` table, and raises a Windows toast for new unread IDs.
5. **OAuth App token refresh:** OAuth Apps issue non-expiring user tokens and no refresh token. The Device Flow uses a public client ID and no client secret: a saved Settings override, the built-in Patchwork app (`BUILTIN_CLIENT_ID`, overridable with `PATCHWORK_GITHUB_CLIENT_ID` at build time), or a value typed on the login screen. Expiry handling covers revoked or expired tokens (`401`).
6. **Packages and Codespaces:** client methods exist, but no screens are implemented. Fine-grained token support for some organisation/team endpoints is limited by GitHub's own fine-grained token coverage.
7. **Repo deletion** requires the `delete_repo` scope on classic PATs; if it is missing, GitHub returns `403` with a message that Patchwork shows.
8. **Issue/PR bodies and comments** support Markdown text. The new issue and new pull request dialogs and PR review comments use multi-line text areas, while several older inline edit forms and prompt values still store single-line `String` fields (see the tracker). GitHub has no public API to upload issue or pull request attachments, so composer file drops insert text as fenced code blocks and other files as local-path Markdown links.
9. **Search result limits:** code search on REST requires authentication, and Search API results are capped by GitHub (1,000 results per query). Patchwork paginates up to 100 items per page and shows "Load more" only when a next page exists.
10. **Rate limits:** REST and GraphQL have separate quotas. The status bar shows the last observed REST (or GraphQL, whichever was reported most recently) quota; a `403`/`429` rate-limit response is shown with the reset estimate. Patchwork does not retry automatically.
11. **Large pushes and 100 MB files:** GitHub rejects any single file larger than 100 MiB in normal Git and recommends pushes under 2 GB. For a giant commit (500 or more changed files, or more than 100 MiB of new file data), Patchwork's chain push uploads the files in bursts of at most 100 MiB (about 105 MB) through a temporary branch named `patchwork-chain-…`, then pushes the original commit and deletes the temporary branch. Force pushes, tag pushes and histories with a merge commit in the unpushed range use a normal push.

## 5. Cloudflare API

The Cloudflare manager uses only the official Cloudflare API (`https://api.cloudflare.com/client/v4`) with `Authorization: Bearer <API token>`. Tokens are stored in Windows Credential Manager under the service `Patchwork.Cloudflare`, one target per saved connection; SQLite stores only connection metadata (label, account ID/name, active selection, status). Tokens are never logged, shown in the UI after entry, passed to Git commands or stored in Git command history.

| Area | Operations in `src/cloudflare/client.rs` | API endpoints | Typical token permission |
|---|---|---|---|
| Token / accounts | verify token, list accounts, list memberships | `GET /user/tokens/verify`, `GET /accounts` | Account Settings: Read |
| Zones / domains | list zones, zone details | `GET /zones`, `GET /zones/{zone_id}` | Zone: Read |
| DNS | list, create, update, delete DNS records | `GET/POST /zones/{zone_id}/dns_records`, `PATCH/DELETE /zones/{zone_id}/dns_records/{id}` | DNS: Edit |
| Workers | list Worker scripts, deployments, delete script | `GET /accounts/{account_id}/workers/scripts`, deployment endpoints where available, `DELETE /accounts/{account_id}/workers/scripts/{name}` | Workers Scripts: Read (Edit to delete) |
| Pages | list projects, deployments, delete project | `GET /accounts/{account_id}/pages/projects`, `/deployments`, `DELETE /accounts/{account_id}/pages/projects/{name}` | Cloudflare Pages: Read (Edit to manage) |
| Tunnels | list tunnels, tunnel details/config, delete tunnel | `GET /accounts/{account_id}/cfd_tunnel`, `DELETE /accounts/{account_id}/cfd_tunnel/{id}` | Cloudflare Tunnel: Read (Edit to delete) |
| Analytics | zone/account HTTP traffic and request counts, bandwidth over time | GraphQL `https://api.cloudflare.com/client/v4/graphql` (`httpRequests1hGroups` / `httpRequestsAdaptiveGroups` and account analytics datasets where available) | Analytics: Read (+ Zone: Read) |

The Accounts & tokens tab shows this least-privilege guidance in the UI and repeats the relevant hint on authentication or permission errors. Cloudflare error responses are mapped into plain messages (invalid token, missing permission, not found, rate limit, network); no Global API Key or account password is requested.

## 6. Troubleshooting permissions

| Symptom | Likely cause | Fix |
|---|---|---|
| `401` / "session expired" banner | Token revoked, expired or deleted | Sign in again; a fresh token is stored |
| `403` with "Resource not accessible by integration" or scope text | PAT lacks the scope or fine-grained permission | Re-issue the PAT with the scope listed in the table above, or adjust fine-grained permissions |
| `404` on a private repository | Token lacks access to the repository | Check the account's repository access and token scopes |
| `422` on create/update | Invalid or missing field (for example an empty title or an existing ref) | Read the message shown; GitHub explains the field |
| Rate limit error | Quota exhausted | Wait for the reset time shown in the status bar; reduce polling in Settings |
| Notifications empty | Token lacks `notifications` scope | Re-issue the PAT with `notifications` |
