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
PRAGMA user_version = 1;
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
}
