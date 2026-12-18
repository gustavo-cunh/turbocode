//! SQLite: abas, sessões, perfis, configurações e log do barramento. Nunca guarda credenciais.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use crate::bus::BusEntry;
use crate::profiles::Profile;
use crate::workspace::{SessionRecord, Workspace};

pub struct Db(Mutex<Connection>);

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS workspaces (
  id TEXT PRIMARY KEY, path TEXT NOT NULL, name TEXT NOT NULL,
  position INTEGER NOT NULL, ui_state TEXT NOT NULL DEFAULT '{}'
);
CREATE TABLE IF NOT EXISTS sessions (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  agent_id TEXT NOT NULL, profile_id TEXT, shell TEXT NOT NULL, title TEXT NOT NULL,
  native_id TEXT, created_at INTEGER NOT NULL, chat INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS profiles (
  id TEXT PRIMARY KEY, agent_id TEXT NOT NULL, name TEXT NOT NULL,
  color TEXT NOT NULL, dir TEXT, created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS bus_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT, workspace_id TEXT NOT NULL, at INTEGER NOT NULL,
  kind TEXT NOT NULL, from_name TEXT NOT NULL, to_name TEXT NOT NULL, text TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS bus_log_ws ON bus_log(workspace_id, id);
";

fn session_row(r: &Row) -> rusqlite::Result<SessionRecord> {
    Ok(SessionRecord {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        agent_id: r.get(2)?,
        profile_id: r.get(3)?,
        shell: r.get(4)?,
        title: r.get(5)?,
        native_id: r.get(6)?,
        created_at: r.get(7)?,
        chat: r.get(8)?,
    })
}

const SESSION_COLS: &str = "id, workspace_id, agent_id, profile_id, shell, title, native_id, created_at, chat";

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
        conn.execute_batch(SCHEMA)?;
        // Bancos criados antes do modo chat.
        if conn.prepare("SELECT chat FROM sessions").is_err() {
            conn.execute("ALTER TABLE sessions ADD COLUMN chat INTEGER NOT NULL DEFAULT 0", [])?;
        }
        Ok(Db(Mutex::new(conn)))
    }

    fn c(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap()
    }

    // --- abas ---

    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id, path, name, ui_state FROM workspaces ORDER BY position")?;
        let rows = st.query_map([], |r| {
            Ok(Workspace { id: r.get(0)?, path: r.get(1)?, name: r.get(2)?, ui_state: r.get(3)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn workspace(&self, id: &str) -> Result<Option<Workspace>> {
        Ok(self.workspaces()?.into_iter().find(|w| w.id == id))
    }

    pub fn add_workspace(&self, w: &Workspace) -> Result<()> {
        self.c().execute(
            "INSERT INTO workspaces (id, path, name, position, ui_state)
             VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(position), 0) + 1 FROM workspaces), ?4)",
            params![w.id, w.path, w.name, w.ui_state],
        )?;
        Ok(())
    }

    pub fn remove_workspace(&self, id: &str) -> Result<()> {
        let c = self.c();
        c.execute("DELETE FROM bus_log WHERE workspace_id = ?1", [id])?;
        c.execute("DELETE FROM settings WHERE key LIKE 'profile:%:' || ?1", [id])?;
        c.execute("DELETE FROM workspaces WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn reorder_workspaces(&self, ids: &[String]) -> Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for (i, id) in ids.iter().enumerate() {
            tx.execute("UPDATE workspaces SET position = ?1 WHERE id = ?2", params![i as i64, id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn save_ui_state(&self, id: &str, state: &str) -> Result<()> {
        self.c().execute("UPDATE workspaces SET ui_state = ?1 WHERE id = ?2", params![state, id])?;
        Ok(())
    }

    // --- sessões ---

    pub fn sessions(&self, workspace_id: &str) -> Result<Vec<SessionRecord>> {
        let c = self.c();
        let mut st = c.prepare(&format!(
            "SELECT {SESSION_COLS} FROM sessions WHERE workspace_id = ?1 ORDER BY created_at"
        ))?;
        let rows = st.query_map([workspace_id], session_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn session(&self, id: &str) -> Result<Option<SessionRecord>> {
        Ok(self
            .c()
            .query_row(&format!("SELECT {SESSION_COLS} FROM sessions WHERE id = ?1"), [id], session_row)
            .optional()?)
    }

    pub fn save_session(&self, s: &SessionRecord) -> Result<()> {
        self.c().execute(
            "INSERT OR REPLACE INTO sessions (id, workspace_id, agent_id, profile_id, shell, title, native_id, created_at, chat)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![s.id, s.workspace_id, s.agent_id, s.profile_id, s.shell, s.title, s.native_id, s.created_at, s.chat],
        )?;
        Ok(())
    }

    pub fn remove_session(&self, id: &str) -> Result<()> {
        self.c().execute("DELETE FROM sessions WHERE id = ?1", [id])?;
        Ok(())
    }

    // --- perfis ---

    pub fn profiles(&self) -> Result<Vec<Profile>> {
        let c = self.c();
        let mut st = c.prepare("SELECT id, agent_id, name, color, dir FROM profiles ORDER BY created_at")?;
        let rows = st.query_map([], |r| {
            Ok(Profile { id: r.get(0)?, agent_id: r.get(1)?, name: r.get(2)?, color: r.get(3)?, dir: r.get(4)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_profile(&self, p: &Profile) -> Result<()> {
        self.c().execute(
            "INSERT INTO profiles (id, agent_id, name, color, dir, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, color = excluded.color",
            params![p.id, p.agent_id, p.name, p.color, p.dir, crate::now_ms()],
        )?;
        Ok(())
    }

    pub fn remove_profile(&self, id: &str) -> Result<()> {
        let c = self.c();
        c.execute("DELETE FROM settings WHERE key LIKE 'profile:%' AND value = ?1", [id])?;
        c.execute("DELETE FROM profiles WHERE id = ?1", [id])?;
        Ok(())
    }

    // --- configurações ---

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.c().query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        match value {
            Some(v) => self.c().execute(
                "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
                params![key, v],
            )?,
            None => self.c().execute("DELETE FROM settings WHERE key = ?1", [key])?,
        };
        Ok(())
    }

    // --- barramento ---

    pub fn log_bus(&self, e: &mut BusEntry) -> Result<()> {
        let c = self.c();
        c.execute(
            "INSERT INTO bus_log (workspace_id, at, kind, from_name, to_name, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![e.workspace_id, e.at, e.kind, e.from, e.to, e.text],
        )?;
        e.id = c.last_insert_rowid();
        Ok(())
    }

    pub fn bus_log(&self, workspace_id: &str) -> Result<Vec<BusEntry>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT id, workspace_id, at, kind, from_name, to_name, text FROM
             (SELECT * FROM bus_log WHERE workspace_id = ?1 ORDER BY id DESC LIMIT 300) ORDER BY id",
        )?;
        let rows = st.query_map([workspace_id], |r| {
            Ok(BusEntry {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                at: r.get(2)?,
                kind: r.get(3)?,
                from: r.get(4)?,
                to: r.get(5)?,
                text: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
