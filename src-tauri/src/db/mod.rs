//! SQLite: abas, sessões, perfis, configurações e log do barramento. Nunca guarda credenciais.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use ts_rs::TS;

use crate::bus::BusEntry;
use crate::profiles::Profile;
use crate::workspace::{SessionRecord, Workspace};

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct MemoryEntry {
    pub id: String,
    pub workspace_id: Option<String>,
    pub key: String,
    pub tags: String,
    pub content: String,
    pub author: String,
    #[ts(type = "number")]
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct SkillItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub instructions: String,
    pub enabled: bool,
    pub builtin: bool,
    #[ts(type = "number")]
    pub installed_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct PromptItem {
    pub id: String,
    pub workspace_id: Option<String>,
    pub title: String,
    pub category: String,
    pub body: String,
    #[ts(type = "number")]
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct ProfileLimit {
    pub agent_id: String,
    pub profile_id: String,
    #[ts(type = "number")]
    pub token_limit: u64,
    pub cost_limit_usd: f64,
    pub warn_pct: u32,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct UsageBucket {
    pub id: String,
    #[ts(type = "number")]
    pub input_tokens: u64,
    #[ts(type = "number")]
    pub output_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct AccountUsage {
    pub agent_id: String,
    pub profile_id: String,
    #[ts(type = "number")]
    pub input_tokens: u64,
    #[ts(type = "number")]
    pub output_tokens: u64,
    pub cost_usd: f64,
    pub limit: Option<ProfileLimit>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct LimitAlert {
    pub agent_id: String,
    pub profile_id: String,
    pub pct: u32,
    pub kind: String,
    pub suggested_profile_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct UsageSummary {
    #[ts(type = "number")]
    pub total_input: u64,
    #[ts(type = "number")]
    pub total_output: u64,
    pub total_cost_usd: f64,
    pub by_agent: Vec<UsageBucket>,
    pub by_account: Vec<AccountUsage>,
    pub by_project: Vec<UsageBucket>,
    pub limits: Vec<ProfileLimit>,
    pub alerts: Vec<LimitAlert>,
}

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
CREATE TABLE IF NOT EXISTS usage_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  at INTEGER NOT NULL,
  workspace_id TEXT NOT NULL,
  session_id TEXT NOT NULL,
  agent_id TEXT NOT NULL,
  profile_id TEXT NOT NULL,
  input_tokens INTEGER NOT NULL DEFAULT 0,
  output_tokens INTEGER NOT NULL DEFAULT 0,
  cost_usd REAL NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS usage_log_at ON usage_log(at);
CREATE TABLE IF NOT EXISTS profile_limits (
  agent_id TEXT NOT NULL,
  profile_id TEXT NOT NULL,
  token_limit INTEGER NOT NULL DEFAULT 0,
  cost_limit_usd REAL NOT NULL DEFAULT 0,
  warn_pct INTEGER NOT NULL DEFAULT 80,
  PRIMARY KEY (agent_id, profile_id)
);
CREATE TABLE IF NOT EXISTS prompts (
  id TEXT PRIMARY KEY,
  workspace_id TEXT,
  title TEXT NOT NULL,
  category TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS memory_entries (
  id TEXT PRIMARY KEY,
  workspace_id TEXT,
  key TEXT NOT NULL,
  tags TEXT NOT NULL DEFAULT '',
  content TEXT NOT NULL,
  author TEXT NOT NULL DEFAULT 'user',
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS memory_ws_key ON memory_entries(workspace_id, key);
CREATE TABLE IF NOT EXISTS skills (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  category TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  instructions TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1,
  builtin INTEGER NOT NULL DEFAULT 0,
  installed_at INTEGER NOT NULL
);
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

    /// Configurações cuja chave começa com `prefix`, sem o prefixo.
    pub fn settings(&self, prefix: &str) -> Result<Vec<(String, String)>> {
        let c = self.c();
        let mut st = c.prepare("SELECT substr(key, length(?1) + 1), value FROM settings WHERE substr(key, 1, length(?1)) = ?1")?;
        let rows = st.query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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

    // --- prompts ---

    pub fn list_prompts(&self, workspace_id: Option<&str>) -> Result<Vec<PromptItem>> {
        let c = self.c();
        let mut st = match workspace_id {
            Some(_) => c.prepare(
                "SELECT id, workspace_id, title, category, body, updated_at FROM prompts
                 WHERE workspace_id IS NULL OR workspace_id = ?1 ORDER BY updated_at DESC",
            )?,
            None => c.prepare(
                "SELECT id, workspace_id, title, category, body, updated_at FROM prompts
                 ORDER BY updated_at DESC",
            )?,
        };
        let map_row = |r: &Row| {
            Ok(PromptItem {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                title: r.get(2)?,
                category: r.get(3)?,
                body: r.get(4)?,
                updated_at: r.get(5)?,
            })
        };
        let rows = match workspace_id {
            Some(ws) => st.query_map([ws], map_row)?.collect::<rusqlite::Result<Vec<_>>>()?,
            None => st.query_map([], map_row)?.collect::<rusqlite::Result<Vec<_>>>()?,
        };
        Ok(rows)
    }

    pub fn save_prompt(&self, p: &PromptItem) -> Result<()> {
        self.c().execute(
            "INSERT INTO prompts (id, workspace_id, title, category, body, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
               workspace_id = excluded.workspace_id,
               title = excluded.title,
               category = excluded.category,
               body = excluded.body,
               updated_at = excluded.updated_at",
            params![p.id, p.workspace_id, p.title, p.category, p.body, p.updated_at],
        )?;
        Ok(())
    }

    pub fn delete_prompt(&self, id: &str) -> Result<()> {
        self.c().execute("DELETE FROM prompts WHERE id = ?1", [id])?;
        Ok(())
    }

    // --- memória compartilhada persistente ---

    pub fn list_memory(&self, workspace_id: Option<&str>, query: Option<&str>) -> Result<Vec<MemoryEntry>> {
        let c = self.c();
        let mut st = match workspace_id {
            Some(_) => c.prepare(
                "SELECT id, workspace_id, key, tags, content, author, updated_at FROM memory_entries
                 WHERE workspace_id IS NULL OR workspace_id = ?1 ORDER BY updated_at DESC",
            )?,
            None => c.prepare(
                "SELECT id, workspace_id, key, tags, content, author, updated_at FROM memory_entries
                 ORDER BY updated_at DESC",
            )?,
        };
        let map_row = |r: &Row| {
            Ok(MemoryEntry {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                key: r.get(2)?,
                tags: r.get(3)?,
                content: r.get(4)?,
                author: r.get(5)?,
                updated_at: r.get(6)?,
            })
        };
        let mut rows = match workspace_id {
            Some(ws) => st.query_map([ws], map_row)?.collect::<rusqlite::Result<Vec<_>>>()?,
            None => st.query_map([], map_row)?.collect::<rusqlite::Result<Vec<_>>>()?,
        };
        if let Some(q) = query.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
            rows.retain(|m| {
                m.key.to_lowercase().contains(&q)
                    || m.tags.to_lowercase().contains(&q)
                    || m.content.to_lowercase().contains(&q)
                    || m.author.to_lowercase().contains(&q)
            });
        }
        Ok(rows)
    }

    /// Só no escopo pedido: um projeto, ou as globais (`None`). Nunca mistura os dois.
    pub fn get_memory_by_key(&self, workspace_id: Option<&str>, key: &str) -> Result<Option<MemoryEntry>> {
        let mut all = self.list_memory(workspace_id, None)?;
        all.retain(|m| m.workspace_id.as_deref() == workspace_id && m.key.eq_ignore_ascii_case(key));
        Ok(all.into_iter().next())
    }

    pub fn save_memory(&self, m: &MemoryEntry) -> Result<()> {
        self.c().execute(
            "INSERT INTO memory_entries (id, workspace_id, key, tags, content, author, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
               workspace_id = excluded.workspace_id,
               key = excluded.key,
               tags = excluded.tags,
               content = excluded.content,
               author = excluded.author,
               updated_at = excluded.updated_at",
            params![m.id, m.workspace_id, m.key, m.tags, m.content, m.author, m.updated_at],
        )?;
        Ok(())
    }

    pub fn delete_memory(&self, id: &str) -> Result<()> {
        self.c().execute("DELETE FROM memory_entries WHERE id = ?1", [id])?;
        Ok(())
    }

    // --- marketplace de skills ---

    pub fn list_skills(&self) -> Result<Vec<SkillItem>> {
        let c = self.c();
        let mut st = c.prepare(
            "SELECT id, name, category, description, instructions, enabled, builtin, installed_at
             FROM skills ORDER BY installed_at DESC, name ASC",
        )?;
        let rows = st.query_map([], |r| {
            Ok(SkillItem {
                id: r.get(0)?,
                name: r.get(1)?,
                category: r.get(2)?,
                description: r.get(3)?,
                instructions: r.get(4)?,
                enabled: r.get::<_, i64>(5)? != 0,
                builtin: r.get::<_, i64>(6)? != 0,
                installed_at: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_skill(&self, s: &SkillItem) -> Result<()> {
        self.c().execute(
            "INSERT INTO skills (id, name, category, description, instructions, enabled, builtin, installed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               category = excluded.category,
               description = excluded.description,
               instructions = excluded.instructions,
               enabled = excluded.enabled",
            params![s.id, s.name, s.category, s.description, s.instructions, s.enabled as i64, s.builtin as i64, s.installed_at],
        )?;
        Ok(())
    }

    pub fn delete_skill(&self, id: &str) -> Result<()> {
        self.c().execute("DELETE FROM skills WHERE id = ?1", [id])?;
        Ok(())
    }

    // --- uso, custos e limites ---

    /// Transforma o gasto acumulado que a CLI informa no gasto desde a última vez.
    pub fn cost_since_last(&self, conversation: &str, total: f64) -> Result<f64> {
        let key = format!("cost:{conversation}");
        let before: f64 = self.setting(&key)?.and_then(|v| v.parse().ok()).unwrap_or(0.0);
        self.set_setting(&key, Some(&total.to_string()))?;
        // Menor que antes: a CLI recomeçou a conta.
        Ok(if total >= before { total - before } else { total })
    }

    pub fn record_usage(
        &self,
        workspace_id: &str,
        session_id: &str,
        agent_id: &str,
        profile_id: &str,
        input_tokens: u64,
        output_tokens: u64,
        cost_usd: f64,
    ) -> Result<()> {
        if input_tokens == 0 && output_tokens == 0 && cost_usd <= 0.0 {
            return Ok(());
        }
        self.c().execute(
            "INSERT INTO usage_log (at, workspace_id, session_id, agent_id, profile_id, input_tokens, output_tokens, cost_usd)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![crate::now_ms(), workspace_id, session_id, agent_id, profile_id, input_tokens as i64, output_tokens as i64, cost_usd],
        )?;
        Ok(())
    }

    pub fn profile_limits(&self) -> Result<Vec<ProfileLimit>> {
        let c = self.c();
        let mut st = c.prepare("SELECT agent_id, profile_id, token_limit, cost_limit_usd, warn_pct FROM profile_limits")?;
        let rows = st.query_map([], |r| {
            Ok(ProfileLimit {
                agent_id: r.get(0)?,
                profile_id: r.get(1)?,
                token_limit: r.get::<_, i64>(2)?.max(0) as u64,
                cost_limit_usd: r.get(3)?,
                warn_pct: r.get::<_, i64>(4)?.clamp(1, 100) as u32,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_profile_limit(&self, l: &ProfileLimit) -> Result<()> {
        if l.token_limit == 0 && l.cost_limit_usd <= 0.0 {
            self.c().execute(
                "DELETE FROM profile_limits WHERE agent_id = ?1 AND profile_id = ?2",
                params![l.agent_id, l.profile_id],
            )?;
            return Ok(());
        }
        self.c().execute(
            "INSERT INTO profile_limits (agent_id, profile_id, token_limit, cost_limit_usd, warn_pct)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(agent_id, profile_id) DO UPDATE SET
               token_limit = excluded.token_limit,
               cost_limit_usd = excluded.cost_limit_usd,
               warn_pct = excluded.warn_pct",
            params![l.agent_id, l.profile_id, l.token_limit as i64, l.cost_limit_usd, l.warn_pct as i64],
        )?;
        Ok(())
    }

    pub fn clear_usage_log(&self) -> Result<()> {
        self.c().execute("DELETE FROM usage_log", [])?;
        Ok(())
    }

    pub fn usage_summary(&self, period_days: u32) -> Result<UsageSummary> {
        let since = if period_days == 0 {
            0
        } else {
            crate::now_ms().saturating_sub((period_days as i64) * 86_400_000)
        };
        let limits = self.profile_limits()?;
        let profiles = self.profiles()?;

        let (by_agent, by_project, raw_accounts) = {
            let c = self.c();
            let mut st_a = c.prepare(
                "SELECT agent_id, SUM(input_tokens), SUM(output_tokens), SUM(cost_usd)
                 FROM usage_log WHERE at >= ?1 GROUP BY agent_id ORDER BY SUM(cost_usd) DESC, SUM(input_tokens + output_tokens) DESC",
            )?;
            let by_agent: Vec<UsageBucket> = st_a
                .query_map([since], |r| {
                    Ok(UsageBucket {
                        id: r.get(0)?,
                        input_tokens: r.get::<_, i64>(1)?.max(0) as u64,
                        output_tokens: r.get::<_, i64>(2)?.max(0) as u64,
                        cost_usd: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;

            let mut st_p = c.prepare(
                "SELECT workspace_id, SUM(input_tokens), SUM(output_tokens), SUM(cost_usd)
                 FROM usage_log WHERE at >= ?1 GROUP BY workspace_id ORDER BY SUM(cost_usd) DESC, SUM(input_tokens + output_tokens) DESC",
            )?;
            let by_project: Vec<UsageBucket> = st_p
                .query_map([since], |r| {
                    Ok(UsageBucket {
                        id: r.get(0)?,
                        input_tokens: r.get::<_, i64>(1)?.max(0) as u64,
                        output_tokens: r.get::<_, i64>(2)?.max(0) as u64,
                        cost_usd: r.get(3)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;

            let mut st_acc = c.prepare(
                "SELECT agent_id, profile_id, SUM(input_tokens), SUM(output_tokens), SUM(cost_usd)
                 FROM usage_log WHERE at >= ?1 GROUP BY agent_id, profile_id ORDER BY SUM(cost_usd) DESC, SUM(input_tokens + output_tokens) DESC",
            )?;
            let raw_accounts: Vec<(String, String, u64, u64, f64)> = st_acc
                .query_map([since], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get::<_, i64>(2)?.max(0) as u64,
                        r.get::<_, i64>(3)?.max(0) as u64,
                        r.get(4)?,
                    ))
                })?
                .collect::<rusqlite::Result<_>>()?;
            (by_agent, by_project, raw_accounts)
        };

        let total_input = by_agent.iter().map(|b| b.input_tokens).sum();
        let total_output = by_agent.iter().map(|b| b.output_tokens).sum();
        let total_cost_usd = by_agent.iter().map(|b| b.cost_usd).sum();

        let by_account: Vec<AccountUsage> = raw_accounts
            .into_iter()
            .map(|(agent_id, profile_id, input_tokens, output_tokens, cost_usd)| {
                let limit = limits.iter().find(|l| l.agent_id == agent_id && l.profile_id == profile_id).cloned();
                AccountUsage { agent_id, profile_id, input_tokens, output_tokens, cost_usd, limit }
            })
            .collect();

        let mut alerts = vec![];
        for acc in &by_account {
            let Some(lim) = &acc.limit else { continue };
            let total_tok = acc.input_tokens + acc.output_tokens;
            let tok_pct = if lim.token_limit > 0 { ((total_tok as f64 / lim.token_limit as f64) * 100.0).round() as u32 } else { 0 };
            let cost_pct = if lim.cost_limit_usd > 0.0 { ((acc.cost_usd / lim.cost_limit_usd) * 100.0).round() as u32 } else { 0 };
            let (pct, kind) = if cost_pct >= tok_pct { (cost_pct, "cost") } else { (tok_pct, "tokens") };
            if pct >= lim.warn_pct {
                // Sugere outro perfil do mesmo agente com menor uso.
                let mut candidates: Vec<String> = vec![crate::profiles::SYSTEM.to_string()];
                candidates.extend(profiles.iter().filter(|p| p.agent_id == acc.agent_id).map(|p| p.id.clone()));
                candidates.retain(|id| id != &acc.profile_id);
                let suggested_profile_id = candidates
                    .into_iter()
                    .min_by_key(|pid| {
                        by_account
                            .iter()
                            .find(|x| x.agent_id == acc.agent_id && x.profile_id == *pid)
                            .map_or(0, |x| x.input_tokens + x.output_tokens)
                    });
                alerts.push(LimitAlert {
                    agent_id: acc.agent_id.clone(),
                    profile_id: acc.profile_id.clone(),
                    pct,
                    kind: kind.into(),
                    suggested_profile_id,
                });
            }
        }

        Ok(UsageSummary {
            total_input,
            total_output,
            total_cost_usd,
            by_agent,
            by_account,
            by_project,
            limits,
            alerts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(id: &str, ws: Option<&str>) -> MemoryEntry {
        MemoryEntry {
            id: id.into(),
            workspace_id: ws.map(Into::into),
            key: "Estilo".into(),
            tags: String::new(),
            content: "x".into(),
            author: "x".into(),
            updated_at: 1,
        }
    }

    #[test]
    fn memoria_de_um_projeto_nao_toca_a_de_outro() {
        let db = Db::memory().unwrap();
        db.save_memory(&memory("1", Some("a"))).unwrap();
        assert!(db.get_memory_by_key(None, "estilo").unwrap().is_none(), "global não acha a do projeto");
        assert!(db.get_memory_by_key(Some("b"), "estilo").unwrap().is_none());
        db.save_memory(&memory("2", None)).unwrap();
        assert_eq!(db.get_memory_by_key(Some("a"), "ESTILO").unwrap().unwrap().id, "1");
        assert_eq!(db.get_memory_by_key(None, "estilo").unwrap().unwrap().id, "2");
        assert!(db.get_memory_by_key(Some("b"), "estilo").unwrap().is_none(), "projeto não acha a global");
    }

    #[test]
    fn gasto_acumulado_vira_gasto_por_resposta() {
        let db = Db::memory().unwrap();
        let turns: Vec<f64> = [1.0, 2.0, 2.0, 3.5].iter().map(|t| db.cost_since_last("c", *t).unwrap()).collect();
        assert_eq!(turns, [1.0, 1.0, 0.0, 1.5]);
        assert_eq!(db.cost_since_last("c", 0.5).unwrap(), 0.5, "a CLI recomeçou a conta");
        assert_eq!(db.cost_since_last("outra", 4.0).unwrap(), 4.0);
    }
}
