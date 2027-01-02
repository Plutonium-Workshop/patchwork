//! Local SQLite storage: settings, account metadata, HTTP cache with ETags, recent
//! repositories, workspaces, local repository list and app alerts.
//!
//! The connection is opened with `rusqlite` and guarded by a mutex; all calls are short
//! local queries and safe to make from the UI thread or background tasks.

use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Mutex;

pub struct Db {
    conn: Mutex<Connection>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccountRow {
    pub id: i64,
    pub login: String,
    pub name: String,
    pub avatar_url: String,
    pub scopes: String,
    pub token_ref: String,
    pub added_at: i64,
}

impl AccountRow {
    pub fn scope_list(&self) -> Vec<String> {
        self.scopes
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }
    pub fn has_scope(&self, scope: &str) -> bool {
        let scopes = self.scope_list();
        scopes.iter().any(|s| s == scope)
            || (scope == "repo" && scopes.iter().any(|s| s == "public_repo"))
    }
}

#[derive(Clone, Debug)]
pub struct CachedResponse {
    pub etag: String,
    pub body: String,
    pub fetched_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecentRepo {
    pub full_name: String,
    pub owner: String,
    pub name: String,
    pub description: String,
    pub is_private: bool,
    pub language: String,
    pub stars: u64,
    pub visited_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    pub last_opened_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceRepo {
    pub workspace_id: i64,
    pub path: String,
    pub name: String,
    pub added_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalRepoRow {
    pub path: String,
    pub name: String,
    pub last_opened: i64,
    pub pinned: bool,
}

/// Picks the repository the user worked on last for the Home screen: the open repository
/// while its folder exists, otherwise the most recently opened repository whose folder still
/// exists. Folders that were only detected (never opened) do not count as a place to continue.
pub fn pick_resume_repo(
    current: Option<&str>,
    rows: &[LocalRepoRow],
    exists: impl Fn(&str) -> bool,
) -> Option<LocalRepoRow> {
    if let Some(cur) = current {
        let cur = cur.trim();
        if !cur.is_empty() && exists(cur) {
            if let Some(row) = rows.iter().find(|r| r.path == cur) {
                return Some(row.clone());
            }
            let name = std::path::Path::new(cur)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "repository".to_string());
            return Some(LocalRepoRow {
                path: cur.to_string(),
                name,
                last_opened: 0,
                pinned: false,
            });
        }
    }
    rows.iter()
        .filter(|r| r.last_opened > 0 && exists(&r.path))
        .max_by_key(|r| r.last_opened)
        .cloned()
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlertRow {
    pub id: i64,
    pub account: String,
    pub title: String,
    pub body: String,
    pub url: String,
    pub created_at: i64,
    pub read: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GitCommandRow {
    pub id: i64,
    pub repo_path: String,
    pub repo_name: String,
    pub command: String,
    pub invocation: String,
    pub success: bool,
    pub output: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CloudflareCredentialRow {
    pub id: i64,
    pub label: String,
    pub token_ref: String,
    pub token_id: String,
    pub status: String,
    pub account_label: String,
    pub added_at: i64,
    pub last_checked_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LocalTemplateRow {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub readme: String,
    pub gitignore: String,
    pub license: String,
    pub extra_files_json: String,
    pub created_at: i64,
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS accounts (
    id INTEGER PRIMARY KEY,
    login TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL DEFAULT '',
    avatar_url TEXT NOT NULL DEFAULT '',
    scopes TEXT NOT NULL DEFAULT '',
    token_ref TEXT NOT NULL,
    added_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS http_cache (
    url TEXT PRIMARY KEY,
    etag TEXT NOT NULL,
    body TEXT NOT NULL,
    fetched_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS recent_repos (
    full_name TEXT PRIMARY KEY,
    owner TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    is_private INTEGER NOT NULL DEFAULT 0,
    language TEXT NOT NULL DEFAULT '',
    stars INTEGER NOT NULL DEFAULT 0,
    visited_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS workspaces (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    last_opened_at INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS workspace_repos (
    workspace_id INTEGER NOT NULL,
    path TEXT NOT NULL,
    name TEXT NOT NULL,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, path)
);
CREATE TABLE IF NOT EXISTS workspace_settings (
    workspace_id INTEGER NOT NULL,
    key TEXT NOT NULL,
    value TEXT NOT NULL,
    PRIMARY KEY (workspace_id, key)
);
CREATE TABLE IF NOT EXISTS local_repos (
    path TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    last_opened INTEGER NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS alerts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account TEXT NOT NULL DEFAULT '',
    title TEXT NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    url TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    read INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS git_command_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    repo_path TEXT NOT NULL,
    repo_name TEXT NOT NULL,
    command TEXT NOT NULL,
    invocation TEXT NOT NULL DEFAULT '',
    success INTEGER NOT NULL,
    output TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_git_history_created ON git_command_history(created_at DESC);
CREATE TABLE IF NOT EXISTS cloudflare_credentials (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL,
    token_ref TEXT NOT NULL UNIQUE,
    token_id TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT '',
    account_label TEXT NOT NULL DEFAULT '',
    added_at INTEGER NOT NULL,
    last_checked_at INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS local_templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    readme TEXT NOT NULL DEFAULT '',
    gitignore TEXT NOT NULL DEFAULT '',
    license TEXT NOT NULL DEFAULT 'MIT',
    extra_files_json TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL
);
PRAGMA user_version = 2;
"#;

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

impl Db {
    pub fn open(path: &Path) -> Result<Db, String> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path).map_err(|e| format!("Could not open local database: {e}"))?;
        let db = Db { conn: Mutex::new(conn) };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Db, String> {
        let conn = Connection::open_in_memory().map_err(|e| format!("Could not open local database: {e}"))?;
        let db = Db { conn: Mutex::new(conn) };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute_batch(SCHEMA).map_err(|e| format!("Database migration failed: {e}"))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---------- key/value settings ----------

    pub fn get_setting(&self, key: &str) -> Option<String> {
        self.lock()
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        self.lock()
            .execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map(|_| ())
            .map_err(|e| format!("Could not save setting: {e}"))
    }

    // ---------- accounts ----------

    pub fn accounts(&self) -> Vec<AccountRow> {
        let conn = self.lock();
        let mut stmt = match conn.prepare("SELECT id, login, name, avatar_url, scopes, token_ref, added_at FROM accounts ORDER BY added_at ASC") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(AccountRow {
                id: r.get(0)?,
                login: r.get(1)?,
                name: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                avatar_url: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                scopes: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                token_ref: r.get(5)?,
                added_at: r.get(6)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn upsert_account(&self, acc: &AccountRow) -> Result<(), String> {
        self.lock()
            .execute(
                "INSERT INTO accounts (id, login, name, avatar_url, scopes, token_ref, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET login = excluded.login, name = excluded.name,
                   avatar_url = excluded.avatar_url, scopes = excluded.scopes, token_ref = excluded.token_ref",
                params![acc.id, acc.login, acc.name, acc.avatar_url, acc.scopes, acc.token_ref, acc.added_at],
            )
            .map(|_| ())
            .map_err(|e| format!("Could not save account: {e}"))
    }

    pub fn remove_account(&self, id: i64) -> Result<(), String> {
        self.lock()
            .execute("DELETE FROM accounts WHERE id = ?1", params![id])
            .map(|_| ())
            .map_err(|e| format!("Could not remove account: {e}"))
    }

    // ---------- HTTP cache ----------

    pub fn cache_get(&self, url: &str) -> Option<CachedResponse> {
        self.lock()
            .query_row(
                "SELECT etag, body, fetched_at FROM http_cache WHERE url = ?1",
                params![url],
                |r| Ok(CachedResponse { etag: r.get(0)?, body: r.get(1)?, fetched_at: r.get(2)? }),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn cache_put(&self, url: &str, etag: &str, body: &str) -> Result<(), String> {
        self.lock()
            .execute(
                "INSERT INTO http_cache (url, etag, body, fetched_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(url) DO UPDATE SET etag = excluded.etag, body = excluded.body, fetched_at = excluded.fetched_at",
                params![url, etag, body, now()],
            )
            .map(|_| ())
            .map_err(|e| format!("Could not update cache: {e}"))
    }

    pub fn cache_clear(&self) -> Result<(), String> {
        self.lock()
            .execute("DELETE FROM http_cache", [])
            .map(|_| ())
            .map_err(|e| format!("Could not clear cache: {e}"))
    }

    pub fn cache_len(&self) -> usize {
        self.lock()
            .query_row("SELECT COUNT(*) FROM http_cache", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize
    }

    // ---------- recent repositories ----------

    pub fn recent_touch(&self, r: &RecentRepo) -> Result<(), String> {
        self.lock()
            .execute(
                "INSERT INTO recent_repos (full_name, owner, name, description, is_private, language, stars, visited_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(full_name) DO UPDATE SET owner = excluded.owner, name = excluded.name,
                   description = excluded.description, is_private = excluded.is_private,
                   language = excluded.language, stars = excluded.stars, visited_at = excluded.visited_at",
                params![r.full_name, r.owner, r.name, r.description, r.is_private as i64, r.language, r.stars as i64, r.visited_at],
            )
            .map(|_| ())
            .map_err(|e| format!("Could not update recent repositories: {e}"))
    }

    pub fn recent_list(&self, limit: usize) -> Vec<RecentRepo> {
        let conn = self.lock();
        let mut stmt = match conn.prepare(
            "SELECT full_name, owner, name, description, is_private, language, stars, visited_at
             FROM recent_repos ORDER BY visited_at DESC LIMIT ?1",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(RecentRepo {
                full_name: r.get(0)?,
                owner: r.get(1)?,
                name: r.get(2)?,
                description: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                is_private: r.get::<_, i64>(4)? != 0,
                language: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                stars: r.get::<_, i64>(6)?.max(0) as u64,
                visited_at: r.get(7)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn recent_remove(&self, full_name: &str) -> Result<(), String> {
        self.lock()
            .execute("DELETE FROM recent_repos WHERE full_name = ?1", params![full_name])
            .map(|_| ())
            .map_err(|e| format!("Could not remove recent repository: {e}"))
    }

    // ---------- workspaces ----------

    pub fn workspaces(&self) -> Vec<Workspace> {
        let conn = self.lock();
        let mut stmt = match conn.prepare("SELECT id, name, created_at, last_opened_at FROM workspaces ORDER BY last_opened_at DESC, name ASC") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(Workspace { id: r.get(0)?, name: r.get(1)?, created_at: r.get(2)?, last_opened_at: r.get(3)? })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn workspace_create(&self, name: &str) -> Result<i64, String> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO workspaces (name, created_at, last_opened_at) VALUES (?1, ?2, ?3)",
            params![name.trim(), now(), now()],
        )
        .map_err(|e| if e.to_string().contains("UNIQUE") { "A workspace with that name already exists.".to_string() } else { format!("Could not create workspace: {e}") })?;
        Ok(conn.last_insert_rowid())
    }

    pub fn workspace_rename(&self, id: i64, name: &str) -> Result<(), String> {
        self.lock()
            .execute("UPDATE workspaces SET name = ?1 WHERE id = ?2", params![name.trim(), id])
            .map(|_| ())
            .map_err(|e| if e.to_string().contains("UNIQUE") { "A workspace with that name already exists.".to_string() } else { format!("Could not rename workspace: {e}") })
    }

    pub fn workspace_delete(&self, id: i64) -> Result<(), String> {
        let conn = self.lock();
        conn.execute("DELETE FROM workspace_repos WHERE workspace_id = ?1", params![id]).map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM workspace_settings WHERE workspace_id = ?1", params![id]).map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM workspaces WHERE id = ?1", params![id]).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn workspace_touch(&self, id: i64) -> Result<(), String> {
        self.lock()
            .execute("UPDATE workspaces SET last_opened_at = ?1 WHERE id = ?2", params![now(), id])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn workspace_repos(&self, workspace_id: i64) -> Vec<WorkspaceRepo> {
        let conn = self.lock();
        let mut stmt = match conn.prepare("SELECT workspace_id, path, name, added_at FROM workspace_repos WHERE workspace_id = ?1 ORDER BY added_at ASC") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![workspace_id], |r| {
            Ok(WorkspaceRepo { workspace_id: r.get(0)?, path: r.get(1)?, name: r.get(2)?, added_at: r.get(3)? })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn workspace_add_repo(&self, workspace_id: i64, path: &str, name: &str) -> Result<(), String> {
        self.lock()
            .execute(
                "INSERT OR IGNORE INTO workspace_repos (workspace_id, path, name, added_at) VALUES (?1, ?2, ?3, ?4)",
                params![workspace_id, path, name, now()],
            )
            .map(|_| ())
            .map_err(|e| format!("Could not add repository to workspace: {e}"))
    }

    pub fn workspace_remove_repo(&self, workspace_id: i64, path: &str) -> Result<(), String> {
        self.lock()
            .execute("DELETE FROM workspace_repos WHERE workspace_id = ?1 AND path = ?2", params![workspace_id, path])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn workspace_setting_get(&self, workspace_id: i64, key: &str) -> Option<String> {
        self.lock()
            .query_row(
                "SELECT value FROM workspace_settings WHERE workspace_id = ?1 AND key = ?2",
                params![workspace_id, key],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn workspace_setting_set(&self, workspace_id: i64, key: &str, value: &str) -> Result<(), String> {
        self.lock()
            .execute(
                "INSERT INTO workspace_settings (workspace_id, key, value) VALUES (?1, ?2, ?3)
                 ON CONFLICT(workspace_id, key) DO UPDATE SET value = excluded.value",
                params![workspace_id, key, value],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    // ---------- local repositories ----------

    pub fn local_touch(&self, path: &str, name: &str) -> Result<(), String> {
        self.lock()
            .execute(
                "INSERT INTO local_repos (path, name, last_opened) VALUES (?1, ?2, ?3)
                 ON CONFLICT(path) DO UPDATE SET name = excluded.name, last_opened = excluded.last_opened",
                params![path, name, now()],
            )
            .map(|_| ())
            .map_err(|e| format!("Could not update local repositories: {e}"))
    }

    /// Adds a repository found in the clone folder without changing the last-opened order.
    pub fn local_register(&self, path: &str, name: &str) -> Result<(), String> {
        self.lock()
            .execute(
                "INSERT OR IGNORE INTO local_repos (path, name, last_opened) VALUES (?1, ?2, 0)",
                params![path, name],
            )
            .map(|_| ())
            .map_err(|e| format!("Could not register local repositories: {e}"))
    }

    pub fn local_list(&self) -> Vec<LocalRepoRow> {
        let conn = self.lock();
        let mut stmt = match conn.prepare("SELECT path, name, last_opened, pinned FROM local_repos ORDER BY pinned DESC, last_opened DESC") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(LocalRepoRow { path: r.get(0)?, name: r.get(1)?, last_opened: r.get(2)?, pinned: r.get::<_, i64>(3)? != 0 })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn local_remove(&self, path: &str) -> Result<(), String> {
        self.lock()
            .execute("DELETE FROM local_repos WHERE path = ?1", params![path])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn local_toggle_pin(&self, path: &str) -> Result<(), String> {
        self.lock()
            .execute("UPDATE local_repos SET pinned = 1 - pinned WHERE path = ?1", params![path])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    // ---------- alerts ----------

    pub fn alerts_add(&self, account: &str, title: &str, body: &str, url: &str) -> Result<i64, String> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO alerts (account, title, body, url, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![account, title, body, url, now()],
        )
        .map_err(|e| e.to_string())?;
        // Keep the alert log bounded.
        let _ = conn.execute("DELETE FROM alerts WHERE id NOT IN (SELECT id FROM alerts ORDER BY created_at DESC LIMIT 300)", []);
        Ok(conn.last_insert_rowid())
    }

    pub fn alerts(&self, limit: usize) -> Vec<AlertRow> {
        let conn = self.lock();
        let mut stmt = match conn.prepare("SELECT id, account, title, body, url, created_at, read FROM alerts ORDER BY created_at DESC, id DESC LIMIT ?1") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(AlertRow {
                id: r.get(0)?,
                account: r.get(1)?,
                title: r.get(2)?,
                body: r.get(3)?,
                url: r.get(4)?,
                created_at: r.get(5)?,
                read: r.get::<_, i64>(6)? != 0,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn alerts_mark_all_read(&self) -> Result<(), String> {
        self.lock()
            .execute("UPDATE alerts SET read = 1 WHERE read = 0", [])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub fn alerts_clear(&self) -> Result<(), String> {
        self.lock()
            .execute("DELETE FROM alerts", [])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    // ---------- git command history ----------

    pub fn git_history_add(&self, repo_path: &str, repo_name: &str, command: &str, invocation: &str, success: bool, output: &str) -> Result<i64, String> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO git_command_history (repo_path, repo_name, command, invocation, success, output, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![repo_path, repo_name, command, invocation, success as i64, output, now()],
        )
        .map_err(|e| format!("Could not save Git history: {e}"))?;
        let id = conn.last_insert_rowid();
        // Keep the history bounded so the local database does not grow without limit.
        let _ = conn.execute(
            "DELETE FROM git_command_history WHERE id NOT IN (SELECT id FROM git_command_history ORDER BY created_at DESC, id DESC LIMIT 2000)",
            [],
        );
        Ok(id)
    }

    fn git_history_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<GitCommandRow> {
        Ok(GitCommandRow {
            id: r.get(0)?,
            repo_path: r.get(1)?,
            repo_name: r.get(2)?,
            command: r.get(3)?,
            invocation: r.get(4)?,
            success: r.get::<_, i64>(5)? != 0,
            output: r.get(6)?,
            created_at: r.get(7)?,
        })
    }

    /// Lists recorded Git operations, newest first. `status` is "all", "success" or "failed".
    pub fn git_history_list(&self, limit: usize, query: &str, status: &str) -> Vec<GitCommandRow> {
        let limit = limit.clamp(1, 500) as i64;
        let trimmed = query.trim();
        let pattern = format!("%{}%", escape_like(trimmed));
        let status_sql = match status {
            "success" => " AND success = 1",
            "failed" => " AND success = 0",
            _ => "",
        };
        let sql = format!(
            "SELECT id, repo_path, repo_name, command, invocation, success, output, created_at
             FROM git_command_history
             WHERE (command LIKE ?1 ESCAPE '\\' OR invocation LIKE ?1 ESCAPE '\\'
                    OR repo_name LIKE ?1 ESCAPE '\\' OR repo_path LIKE ?1 ESCAPE '\\'
                    OR output LIKE ?1 ESCAPE '\\'){status_sql}
             ORDER BY created_at DESC, id DESC LIMIT ?2"
        );
        let conn = self.lock();
        let mut stmt = match conn.prepare(&sql) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![pattern, limit], Self::git_history_row);
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn git_history_get(&self, id: i64) -> Option<GitCommandRow> {
        self.lock()
            .query_row(
                "SELECT id, repo_path, repo_name, command, invocation, success, output, created_at
                 FROM git_command_history WHERE id = ?1",
                params![id],
                Self::git_history_row,
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn git_history_clear(&self) -> Result<(), String> {
        self.lock()
            .execute("DELETE FROM git_command_history", [])
            .map(|_| ())
            .map_err(|e| format!("Could not clear Git history: {e}"))
    }

    // ---------- Cloudflare credential metadata ----------

    pub fn cloudflare_credentials(&self) -> Vec<CloudflareCredentialRow> {
        let conn = self.lock();
        let mut stmt = match conn.prepare(
            "SELECT id, label, token_ref, token_id, status, account_label, added_at, last_checked_at
             FROM cloudflare_credentials ORDER BY added_at ASC, id ASC",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(CloudflareCredentialRow {
                id: r.get(0)?,
                label: r.get(1)?,
                token_ref: r.get(2)?,
                token_id: r.get(3)?,
                status: r.get(4)?,
                account_label: r.get(5)?,
                added_at: r.get(6)?,
                last_checked_at: r.get(7)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn cloudflare_credential_add(&self, label: &str, token_ref: &str, token_id: &str, status: &str, account_label: &str) -> Result<i64, String> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO cloudflare_credentials (label, token_ref, token_id, status, account_label, added_at, last_checked_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
            params![label.trim(), token_ref, token_id, status, account_label, now()],
        )
        .map_err(|e| {
            if e.to_string().contains("UNIQUE") {
                "A Cloudflare connection with that identifier already exists.".to_string()
            } else {
                format!("Could not save Cloudflare connection: {e}")
            }
        })?;
        Ok(conn.last_insert_rowid())
    }

    pub fn cloudflare_credential_update(&self, id: i64, label: &str, token_id: &str, status: &str, account_label: &str, last_checked_at: i64) -> Result<(), String> {
        self.lock()
            .execute(
                "UPDATE cloudflare_credentials SET label = ?1, token_id = ?2, status = ?3, account_label = ?4, last_checked_at = ?5 WHERE id = ?6",
                params![label.trim(), token_id, status, account_label, last_checked_at, id],
            )
            .map(|_| ())
            .map_err(|e| format!("Could not update Cloudflare connection: {e}"))
    }

    pub fn cloudflare_credential_update_status(&self, id: i64, status: &str, last_checked_at: i64) -> Result<(), String> {
        self.lock()
            .execute(
                "UPDATE cloudflare_credentials SET status = ?1, last_checked_at = ?2 WHERE id = ?3",
                params![status, last_checked_at, id],
            )
            .map(|_| ())
            .map_err(|e| format!("Could not update Cloudflare connection: {e}"))
    }

    pub fn cloudflare_credential_remove(&self, id: i64) -> Result<(), String> {
        self.lock()
            .execute("DELETE FROM cloudflare_credentials WHERE id = ?1", params![id])
            .map(|_| ())
            .map_err(|e| format!("Could not remove Cloudflare connection: {e}"))
    }

    // ---------- local templates ----------

    pub fn local_templates(&self) -> Vec<LocalTemplateRow> {
        let conn = self.lock();
        let mut stmt = match conn.prepare(
            "SELECT id, name, description, readme, gitignore, license, extra_files_json, created_at
             FROM local_templates ORDER BY created_at ASC, id ASC",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| {
            Ok(LocalTemplateRow {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                readme: r.get(3)?,
                gitignore: r.get(4)?,
                license: r.get(5)?,
                extra_files_json: r.get(6)?,
                created_at: r.get(7)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(|r| r.ok()).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn local_template_save(&self, row: &LocalTemplateRow) -> Result<i64, String> {
        let conn = self.lock();
        if row.id <= 0 {
            let created_at = if row.created_at > 0 { row.created_at } else { now() };
            conn.execute(
                "INSERT INTO local_templates (name, description, readme, gitignore, license, extra_files_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![row.name.trim(), row.description, row.readme, row.gitignore, row.license, row.extra_files_json, created_at],
            )
            .map_err(|e| format!("Could not save template: {e}"))?;
            Ok(conn.last_insert_rowid())
        } else {
            conn.execute(
                "UPDATE local_templates SET name = ?1, description = ?2, readme = ?3, gitignore = ?4, license = ?5, extra_files_json = ?6 WHERE id = ?7",
                params![row.name.trim(), row.description, row.readme, row.gitignore, row.license, row.extra_files_json, row.id],
            )
            .map_err(|e| format!("Could not save template: {e}"))?;
            Ok(row.id)
        }
    }

    pub fn local_template_delete(&self, id: i64) -> Result<(), String> {
        self.lock()
            .execute("DELETE FROM local_templates WHERE id = ?1", params![id])
            .map(|_| ())
            .map_err(|e| format!("Could not delete template: {e}"))
    }
}

fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '%' | '_' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_accounts_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting("theme", "midnight").unwrap();
        assert_eq!(db.get_setting("theme").as_deref(), Some("midnight"));
        assert_eq!(db.get_setting("missing"), None);

        let acc = AccountRow {
            id: 42,
            login: "octocat".into(),
            name: "The Octocat".into(),
            avatar_url: "https://example.invalid/a.png".into(),
            scopes: "repo, gist".into(),
            token_ref: "account-42".into(),
            added_at: 100,
        };
        db.upsert_account(&acc).unwrap();
        assert_eq!(db.accounts(), vec![acc.clone()]);
        assert!(db.accounts()[0].has_scope("repo"));
        assert!(db.accounts()[0].has_scope("gist"));
        assert!(!db.accounts()[0].has_scope("admin:org"));
        db.remove_account(42).unwrap();
        assert!(db.accounts().is_empty());
    }

    #[test]
    fn http_cache_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        assert!(db.cache_get("https://api.github.com/user").is_none());
        db.cache_put("https://api.github.com/user", "\"etag1\"", r#"{"login":"a"}"#).unwrap();
        let hit = db.cache_get("https://api.github.com/user").unwrap();
        assert_eq!(hit.etag, "\"etag1\"");
        assert_eq!(hit.body, r#"{"login":"a"}"#);
        db.cache_put("https://api.github.com/user", "\"etag2\"", r#"{"login":"b"}"#).unwrap();
        assert_eq!(db.cache_len(), 1);
        assert_eq!(db.cache_get("https://api.github.com/user").unwrap().body, r#"{"login":"b"}"#);
        db.cache_clear().unwrap();
        assert_eq!(db.cache_len(), 0);
    }

    #[test]
    fn workspaces_and_repos() {
        let db = Db::open_in_memory().unwrap();
        let id = db.workspace_create("Backend").unwrap();
        assert!(db.workspace_create("Backend").is_err());
        db.workspace_add_repo(id, "C:/src/api", "api").unwrap();
        db.workspace_add_repo(id, "C:/src/api", "api").unwrap();
        assert_eq!(db.workspace_repos(id).len(), 1);
        db.workspace_setting_set(id, "shell", "cmd.exe").unwrap();
        assert_eq!(db.workspace_setting_get(id, "shell").as_deref(), Some("cmd.exe"));
        db.workspace_rename(id, "Services").unwrap();
        assert_eq!(db.workspaces()[0].name, "Services");
        db.workspace_remove_repo(id, "C:/src/api").unwrap();
        assert!(db.workspace_repos(id).is_empty());
        db.workspace_delete(id).unwrap();
        assert!(db.workspaces().is_empty());
    }

    #[test]
    fn recent_repos_are_ordered_by_visit() {
        let db = Db::open_in_memory().unwrap();
        for (name, ts) in [("a/one", 10), ("b/two", 30), ("c/three", 20)] {
            let (owner, repo) = name.split_once('/').unwrap();
            db.recent_touch(&RecentRepo {
                full_name: name.into(),
                owner: owner.into(),
                name: repo.into(),
                description: String::new(),
                is_private: false,
                language: String::new(),
                stars: 0,
                visited_at: ts,
            })
            .unwrap();
        }
        let list = db.recent_list(10);
        assert_eq!(list[0].full_name, "b/two");
        assert_eq!(list[2].full_name, "a/one");
        db.recent_touch(&RecentRepo {
            full_name: "a/one".into(),
            owner: "a".into(),
            name: "one".into(),
            description: String::new(),
            is_private: false,
            language: String::new(),
            stars: 0,
            visited_at: 50,
        })
        .unwrap();
        assert_eq!(db.recent_list(10)[0].full_name, "a/one");
        assert_eq!(db.recent_list(10).len(), 3);
    }

    #[test]
    fn pick_resume_repo_prefers_open_repo_then_latest_existing() {
        use super::{pick_resume_repo, LocalRepoRow};
        let row = |path: &str, name: &str, last_opened: i64, pinned: bool| LocalRepoRow {
            path: path.into(),
            name: name.into(),
            last_opened,
            pinned,
        };
        let rows = vec![
            row("C:/dev/pinned", "pinned", 10, true),
            row("C:/dev/latest", "latest", 50, false),
            row("C:/dev/older", "older", 30, false),
            row("C:/dev/gone", "gone", 90, false),
            row("C:/dev/detected", "detected", 0, false),
        ];
        let exists = |p: &str| p != "C:/dev/gone";
        // The open repository wins even if another was opened later.
        assert_eq!(pick_resume_repo(Some("C:/dev/older"), &rows, exists).unwrap().path, "C:/dev/older");
        // Without an open repository, the newest opened folder that still exists wins.
        assert_eq!(pick_resume_repo(None, &rows, exists).unwrap().path, "C:/dev/latest");
        // A deleted open folder falls back to the newest existing folder; pinned order does not matter.
        assert_eq!(pick_resume_repo(Some("C:/dev/gone"), &rows, exists).unwrap().path, "C:/dev/latest");
        // Never-opened detected folders do not count as a place to continue.
        assert!(pick_resume_repo(None, &[row("C:/dev/detected", "detected", 0, false)], exists).is_none());
        // An open folder missing from the list still counts while it exists.
        let open = pick_resume_repo(Some("D:/work/new"), &rows, |p| p == "D:/work/new").unwrap();
        assert_eq!((open.path.as_str(), open.name.as_str()), ("D:/work/new", "new"));
        assert!(pick_resume_repo(None, &[], exists).is_none());
    }

    #[test]
    fn local_register_keeps_order_and_ignores_duplicates() {
        let db = Db::open_in_memory().unwrap();
        db.local_touch("C:/src/old", "old").unwrap();
        db.local_register("C:/src/new", "new").unwrap();
        db.local_register("C:/src/new", "new").unwrap();
        let list = db.local_list();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].path, "C:/src/old");
        let new = list.iter().find(|row| row.path == "C:/src/new").unwrap();
        assert_eq!(new.last_opened, 0);
        // Registering a known path does not reset its last-opened time.
        let before = list.iter().find(|row| row.path == "C:/src/old").unwrap().last_opened;
        db.local_register("C:/src/old", "old").unwrap();
        let after = db.local_list().into_iter().find(|row| row.path == "C:/src/old").unwrap().last_opened;
        assert_eq!(before, after);
    }

    #[test]
    fn alerts_and_local_repos() {
        let db = Db::open_in_memory().unwrap();
        db.alerts_add("octocat", "New review", "PR #1", "patchwork://pr/o/r/1").unwrap();
        let alerts = db.alerts(10);
        assert_eq!(alerts.len(), 1);
        assert!(!alerts[0].read);
        db.alerts_mark_all_read().unwrap();
        assert!(db.alerts(10)[0].read);

        db.local_touch("C:/src/a", "a").unwrap();
        db.local_touch("C:/src/b", "b").unwrap();
        db.local_toggle_pin("C:/src/a").unwrap();
        let list = db.local_list();
        assert_eq!(list[0].path, "C:/src/a");
        assert!(list[0].pinned);
        db.local_remove("C:/src/a").unwrap();
        assert_eq!(db.local_list().len(), 1);
    }

    #[test]
    fn git_history_add_list_filter_and_clear() {
        let db = Db::open_in_memory().unwrap();
        let a = db.git_history_add("C:/src/one", "one", "Fetch", "git fetch --prune", true, "From github.com\nup to date").unwrap();
        let b = db.git_history_add("C:/src/two", "two", "Push", "git push", false, "remote: permission denied").unwrap();
        assert!(a > 0 && b > a);
        assert_eq!(db.git_history_list(10, "", "all").len(), 2);
        // Newest first.
        assert_eq!(db.git_history_list(10, "", "all")[0].command, "Push");
        let ok = db.git_history_list(10, "", "success");
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0].command, "Fetch");
        let failed = db.git_history_list(10, "", "failed");
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].repo_name, "two");
        // Search covers command, repo and output, case-insensitively.
        assert_eq!(db.git_history_list(10, "permission", "all").len(), 1);
        assert_eq!(db.git_history_list(10, "FETCH", "all").len(), 1);
        assert_eq!(db.git_history_list(10, "src/one", "all").len(), 1);
        assert!(db.git_history_list(10, "nomatch", "all").is_empty());
        // LIKE wildcards in the query are treated literally.
        assert!(db.git_history_list(10, "%", "all").is_empty());
        assert_eq!(db.git_history_get(a).unwrap().repo_path, "C:/src/one");
        assert!(db.git_history_get(9999).is_none());
        db.git_history_clear().unwrap();
        assert!(db.git_history_list(10, "", "all").is_empty());
    }

    #[test]
    fn cloudflare_credentials_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let id = db.cloudflare_credential_add("Personal", "cloudflare-1", "tok-1", "ok", "Personal Account").unwrap();
        let rows = db.cloudflare_credentials();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "Personal");
        assert_eq!(rows[0].token_ref, "cloudflare-1");
        assert!(rows[0].last_checked_at == 0);
        assert!(db.cloudflare_credential_add("Duplicate", "cloudflare-1", "", "", "").is_err());
        db.cloudflare_credential_update(id, "Work", "tok-2", "ok", "Work Account", 123).unwrap();
        let rows = db.cloudflare_credentials();
        assert_eq!(rows[0].label, "Work");
        assert_eq!(rows[0].token_id, "tok-2");
        assert_eq!(rows[0].account_label, "Work Account");
        assert_eq!(rows[0].last_checked_at, 123);
        db.cloudflare_credential_update_status(id, "error", 456).unwrap();
        let rows = db.cloudflare_credentials();
        assert_eq!(rows[0].status, "error");
        assert_eq!(rows[0].last_checked_at, 456);
        db.cloudflare_credential_remove(id).unwrap();
        assert!(db.cloudflare_credentials().is_empty());
    }

    #[test]
    fn local_templates_save_update_delete() {
        let db = Db::open_in_memory().unwrap();
        let mut row = LocalTemplateRow {
            name: "My Template".into(),
            description: "Custom starter".into(),
            readme: "# Hi".into(),
            gitignore: "target/\n".into(),
            license: "MIT".into(),
            extra_files_json: "[]".into(),
            ..Default::default()
        };
        let id = db.local_template_save(&row).unwrap();
        assert!(id > 0);
        assert_eq!(db.local_templates().len(), 1);
        row.id = id;
        row.name = "Renamed".into();
        row.readme = "# Updated".into();
        assert_eq!(db.local_template_save(&row).unwrap(), id);
        let saved = db.local_templates();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "Renamed");
        assert_eq!(saved[0].readme, "# Updated");
        db.local_template_delete(id).unwrap();
        assert!(db.local_templates().is_empty());
    }
}
