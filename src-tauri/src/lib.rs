//! Toda a lógica do app, sem dependência do Tauri. `Core` junta os módulos; a interface recebe
//! novidades pelo trait `Ui`.

pub mod agents;
pub mod bus;
pub mod chat;
pub mod db;
pub mod git;
pub mod github;
pub mod processes;
pub mod profiles;
pub mod projects;
pub mod pty;
pub mod remote;
pub mod updates;
pub mod workspace;

use anyhow::{anyhow, bail, ensure, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ts_rs::TS;

use agents::{launch, AgentCatalog, AgentDef, ChatDef};
use bus::{Bus, BusConfirm, BusEntry, Peer};
use chat::model::{Answer, ChatItem, ChatPatch, ChatState};
use chat::{ChatManager, ChatSpec};
use db::Db;
use pty::{PtyManager, SpawnSpec, Status, StatusRules};
use workspace::history::{self, Conversation, HistoryMessage, Source};
use workspace::SessionRecord;

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// O que o backend avisa por conta própria.
#[derive(Clone, Debug, Serialize, TS)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub enum UiEvent {
    Status { id: String, status: Status, exit_code: Option<u32> },
    BusLog { entry: BusEntry },
    BusConfirm { request: BusConfirm },
    /// Andamento de um projeto sendo baixado, de 0 a 100.
    Clone { id: String, percent: u32 },
    Chat {
        id: String,
        #[ts(type = "number")]
        rev: u64,
        patch: ChatPatch,
    },
    SessionCreated { session: SessionInfo, open_in_grid: bool },
    UiAction { workspace_id: String, action: String, payload: String },
}

pub trait Ui: Send + Sync + 'static {
    fn emit(&self, event: UiEvent);
}

#[derive(Clone, Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct SessionInfo {
    #[serde(flatten)]
    pub record: SessionRecord,
    pub status: Status,
}

#[derive(Clone, Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "types.ts")]
pub struct NewSession {
    pub workspace_id: String,
    pub agent_id: String,
    /// Vazio = perfil em vigor no projeto.
    pub profile_id: Option<String>,
    pub shell: Option<String>,
    /// Conversa existente a retomar.
    pub native_id: Option<String>,
    pub title: Option<String>,
    /// Vazio = chat, se o agente tiver e o usuário não preferir o terminal.
    pub chat: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "types.ts")]
pub enum StartMode {
    New,
    Resume,
    Login,
}

pub struct Core {
    pub db: Db,
    pub ptys: PtyManager,
    pub chats: ChatManager,
    pub bus: Arc<Bus>,
    pub data_dir: PathBuf,
    pub auth: github::auth::Auth,
    pub clones: git::clone::Clones,
    pub remote: remote::RemoteServer,
    tickets: projects::Tickets,
    catalog: RwLock<AgentCatalog>,
    mcp_url: String,
    hub: Arc<Hub>,
}

/// Recebe eventos dos ptys e do barramento e repassa à interface.
struct Hub {
    ui: Arc<dyn Ui>,
    core: OnceLock<std::sync::Weak<Core>>,
}

impl Hub {
    fn core(&self) -> Option<Arc<Core>> {
        self.core.get()?.upgrade()
    }
}

impl pty::PtyEvents for Hub {
    fn status(&self, id: &str, status: Status, exit_code: Option<u32>) {
        if exit_code.is_some() {
            if let Some(core) = self.core() {
                core.bus.unregister(id);
                core.tickets.end_session(id);
            }
        }
        self.ui.emit(UiEvent::Status { id: id.into(), status, exit_code });
    }
}

impl chat::ChatEvents for Hub {
    fn status(&self, id: &str, status: Status, exit_code: Option<u32>) {
        pty::PtyEvents::status(self, id, status, exit_code);
    }

    fn patch(&self, id: &str, rev: u64, patch: ChatPatch) {
        self.ui.emit(UiEvent::Chat { id: id.into(), rev, patch });
    }

    fn native_id(&self, id: &str, native_id: &str) {
        let Some(core) = self.core() else { return };
        if let Ok(mut rec) = core.record(id) {
            rec.native_id = Some(native_id.into());
            let _ = core.db.save_session(&rec);
        }
    }

    fn usage(&self, id: &str, delta: chat::model::UsageDelta) {
        let Some(core) = self.core() else { return };
        let Ok(rec) = core.record(id) else { return };
        let profile = rec.profile_id.as_deref().unwrap_or(profiles::SYSTEM);
        let cost = if delta.cost_usd > 0.0 {
            delta.cost_usd
        } else {
            estimate_cost(&rec.agent_id, delta.input_tokens, delta.output_tokens)
        };
        let _ = core.db.record_usage(&rec.workspace_id, &rec.id, &rec.agent_id, profile, delta.input_tokens, delta.output_tokens, cost);
    }
}

fn estimate_cost(agent_id: &str, input: u64, output: u64) -> f64 {
    let (in_rate, out_rate) = match agent_id {
        "claude" => (3.0, 15.0),
        "codex" => (2.5, 10.0),
        "gemini" => (1.25, 5.0),
        _ => (2.0, 8.0),
    };
    (input as f64 / 1_000_000.0) * in_rate + (output as f64 / 1_000_000.0) * out_rate
}

impl bus::Host for Hub {
    fn peers(&self, workspace_id: &str) -> Vec<Peer> {
        let Some(core) = self.core() else { return vec![] };
        let sessions = core.db.sessions(workspace_id).unwrap_or_default();
        sessions
            .into_iter()
            .filter(|s| s.agent_id != launch::TERMINAL)
            .filter_map(|s| {
                let status = match core.status(&s.id)? {
                    Status::Idle => "ocioso",
                    Status::Working => "trabalhando",
                    Status::Awaiting => "aguardando o usuário",
                    Status::Error | Status::Exited => return None,
                };
                let agent = core.agent(&s.agent_id).map_or(s.agent_id.clone(), |a| a.name);
                Some(Peer { session_id: s.id, name: s.title, agent, status: status.into() })
            })
            .collect()
    }

    fn ready(&self, id: &str) -> bool {
        self.core().is_some_and(|c| c.ptys.ready_for_message(id) || c.chats.status(id) == Some(Status::Idle))
    }

    fn running(&self, id: &str) -> bool {
        self.core().is_some_and(|c| c.is_running(id))
    }

    fn deliver(&self, id: &str, text: &str) -> Result<()> {
        let core = self.core().ok_or_else(|| anyhow!("app encerrando"))?;
        if core.chats.is_running(id) {
            return core.chats.prompt(id, text);
        }
        core.ptys.submit_text(id, text)
    }

    fn log(&self, mut entry: BusEntry) {
        if let Some(core) = self.core() {
            let _ = core.db.log_bus(&mut entry);
        }
        self.ui.emit(UiEvent::BusLog { entry });
    }

    fn confirm(&self, request: BusConfirm) {
        self.ui.emit(UiEvent::BusConfirm { request });
    }

    fn available_agents(&self) -> Vec<(String, String)> {
        let Some(core) = self.core() else { return vec![] };
        let list = core
            .catalog
            .read()
            .unwrap()
            .agents
            .iter()
            .filter(|a| agents::find(&a.command).is_some())
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect();
        list
    }

    fn spawn_agent(&self, workspace_id: &str, agent_id: &str, title: Option<String>) -> Result<String> {
        let core = self.core().ok_or_else(|| anyhow!("app encerrando"))?;
        let info = core.create_session(NewSession {
            workspace_id: workspace_id.into(),
            agent_id: agent_id.into(),
            profile_id: None,
            shell: None,
            native_id: None,
            title,
            chat: None,
        })?;
        core.start_session(&info.record.id, StartMode::New, 120, 30)?;
        let fresh = core.info(info.record);
        let name = fresh.record.title.clone();
        self.ui.emit(UiEvent::SessionCreated { session: fresh, open_in_grid: true });
        Ok(name)
    }

    fn stop_agent(&self, workspace_id: &str, name: &str) -> Result<()> {
        let core = self.core().ok_or_else(|| anyhow!("app encerrando"))?;
        let target = core
            .db
            .sessions(workspace_id)?
            .into_iter()
            .find(|s| s.agent_id != launch::TERMINAL && s.title.eq_ignore_ascii_case(name))
            .ok_or_else(|| anyhow!("agente \"{name}\" não encontrado neste projeto"))?;
        core.stop_and_wait(&target.id);
        Ok(())
    }

    fn ade_tool(&self, workspace_id: &str, sender: &str, name: &str, args: &serde_json::Value) -> Result<String> {
        let core = self.core().ok_or_else(|| anyhow!("app encerrando"))?;
        let s = |k: &str| args[k].as_str().unwrap_or_default();
        match name {
            "memory_set" => {
                let key = s("key").trim();
                let content = s("content");
                ensure!(!key.is_empty() && !content.is_empty(), "key e content são obrigatórios");
                let global = args["global"].as_bool().unwrap_or(false);
                let ws_scope = if global { None } else { Some(workspace_id.to_string()) };
                let existing = core.db.get_memory_by_key(ws_scope.as_deref(), key)?;
                let entry = db::MemoryEntry {
                    id: existing.map_or_else(|| uuid::Uuid::new_v4().to_string(), |e| e.id),
                    workspace_id: ws_scope,
                    key: key.into(),
                    tags: s("tags").into(),
                    content: content.into(),
                    author: sender.into(),
                    updated_at: now_ms(),
                };
                core.db.save_memory(&entry)?;
                Ok(format!("Memória \"{key}\" salva."))
            }
            "memory_get" => {
                let key = s("key").trim();
                match core.db.get_memory_by_key(Some(workspace_id), key)? {
                    Some(m) => Ok(serde_json::to_string_pretty(&m)?),
                    None => Ok(format!("Nenhuma memória encontrada para \"{key}\".")),
                }
            }
            "memory_search" => {
                let list = core.db.list_memory(Some(workspace_id), Some(s("query")))?;
                Ok(serde_json::to_string_pretty(&list)?)
            }
            "memory_list" => {
                let list = core.db.list_memory(Some(workspace_id), None)?;
                let brief: Vec<_> = list
                    .into_iter()
                    .map(|m| serde_json::json!({"id": m.id, "key": m.key, "tags": m.tags, "author": m.author, "global": m.workspace_id.is_none()}))
                    .collect();
                Ok(serde_json::to_string_pretty(&brief)?)
            }
            "memory_delete" => {
                let key = s("key").trim();
                if let Some(m) = core.db.get_memory_by_key(Some(workspace_id), key)? {
                    core.db.delete_memory(&m.id)?;
                    Ok(format!("Memória \"{key}\" removida."))
                } else {
                    core.db.delete_memory(key)?;
                    Ok("Removido.".into())
                }
            }
            "workspace_info" => {
                let ws = core.db.workspace(workspace_id)?.ok_or_else(|| anyhow!("projeto não encontrado"))?;
                let peers = self.peers(workspace_id);
                Ok(serde_json::to_string_pretty(&serde_json::json!({
                    "id": ws.id, "name": ws.name, "path": ws.path, "agents": peers
                }))?)
            }
            "list_files" => {
                let root = core.root(workspace_id)?;
                let mut files = workspace::list_all_files(&root)?;
                let f = s("filter").trim().to_lowercase();
                if !f.is_empty() {
                    files.retain(|p| p.to_lowercase().contains(&f));
                }
                files.truncate(200);
                Ok(files.join("\n"))
            }
            "read_file" => {
                let root = core.root(workspace_id)?;
                let f = workspace::read_file(&root, s("path"))?;
                Ok(f.text)
            }
            "write_file" => {
                let root = core.root(workspace_id)?;
                workspace::write_file(&root, s("path"), s("content"), None)?;
                Ok(format!("Arquivo {} salvo.", s("path")))
            }
            "search_code" => {
                let root = core.root(workspace_id)?;
                let hits = workspace::search(&root, s("query"), args["regex"].as_bool().unwrap_or(false), false)?;
                Ok(serde_json::to_string_pretty(&hits.into_iter().take(60).collect::<Vec<_>>())?)
            }
            "git_status" => {
                let root = core.root(workspace_id)?;
                Ok(serde_json::to_string_pretty(&git::status(&root)?)?)
            }
            "git_diff" => {
                let root = core.root(workspace_id)?;
                let d = git::diff(&root, s("path"), None, false)?;
                Ok(serde_json::to_string_pretty(&d)?)
            }
            "git_branches" => {
                let root = core.root(workspace_id)?;
                Ok(serde_json::to_string_pretty(&git::branches(&root)?)?)
            }
            "list_processes" => {
                let ws: Vec<(String, String)> = core.db.workspaces()?.into_iter().map(|w| (w.id, w.path)).collect();
                let list = processes::list_processes(&ws, Some(workspace_id))?;
                Ok(serde_json::to_string_pretty(&list)?)
            }
            "kill_process" => {
                let pid = args["pid"].as_u64().ok_or_else(|| anyhow!("falta pid"))? as u32;
                processes::kill_process(pid)?;
                Ok(format!("Processo {pid} encerrado."))
            }
            "list_skills" => {
                let list: Vec<_> = core
                    .db
                    .list_skills()?
                    .into_iter()
                    .filter(|sk| sk.enabled)
                    .map(|sk| serde_json::json!({"id": sk.id, "name": sk.name, "category": sk.category, "description": sk.description}))
                    .collect();
                Ok(serde_json::to_string_pretty(&list)?)
            }
            "get_skill" => {
                let q = s("name").trim();
                let found = core
                    .db
                    .list_skills()?
                    .into_iter()
                    .find(|sk| sk.id.eq_ignore_ascii_case(q) || sk.name.eq_ignore_ascii_case(q));
                match found {
                    Some(sk) => Ok(format!("# {}\n\n{}", sk.name, sk.instructions)),
                    None => Ok(format!("Skill \"{q}\" não encontrada.")),
                }
            }
            "list_prompts" => {
                let list = core.db.list_prompts(Some(workspace_id))?;
                Ok(serde_json::to_string_pretty(&list)?)
            }
            "open_file_in_editor" => {
                let payload = serde_json::json!({"path": s("path"), "line": args["line"].as_u64()}).to_string();
                self.ui.emit(UiEvent::UiAction { workspace_id: workspace_id.into(), action: "openFile".into(), payload });
                Ok(format!("Arquivo {} aberto no editor.", s("path")))
            }
            "open_preview" | "open_browser" => {
                let url = s("url");
                ensure!(!url.is_empty(), "url é obrigatória");
                self.ui.emit(UiEvent::UiAction { workspace_id: workspace_id.into(), action: "openPreview".into(), payload: url.into() });
                Ok(format!("Browser/Preview aberto ao vivo em {url}."))
            }
            "squad_spawn" => {
                let workers = args["workers"].as_array().ok_or_else(|| anyhow!("falta array workers"))?;
                ensure!(!workers.is_empty() && workers.len() <= 8, "envie entre 1 e 8 workers");
                let mut spawned = Vec::new();
                for w in workers {
                    let ag = w["agent_id"].as_str().unwrap_or("claude");
                    let role = w["role"].as_str().or_else(|| w["title"].as_str()).map(String::from);
                    let task = w["task"].as_str().unwrap_or_default().trim();
                    let name = self.spawn_agent(workspace_id, ag, role)?;
                    if !task.is_empty() {
                        if let Some(rec) = core.db.sessions(workspace_id)?.into_iter().find(|r| r.title == name) {
                            let msg = format!("[Tarefa do Maestro {sender}]\n{task}");
                            if rec.chat {
                                let _ = core.chat_prompt(&rec.id, &msg);
                            } else {
                                let _ = core.input(&rec.id, &format!("{msg}\r"));
                            }
                        }
                    }
                    spawned.push(name);
                }
                Ok(format!("Squad disparado em panes visíveis: {}", spawned.join(", ")))
            }
            "handoff_submit" => {
                let summary = s("summary").trim();
                ensure!(!summary.is_empty(), "summary é obrigatório");
                let artifacts = s("artifacts");
                let preview_url = s("preview_url").trim();
                let entry = db::MemoryEntry {
                    id: uuid::Uuid::new_v4().to_string(),
                    workspace_id: Some(workspace_id.into()),
                    key: format!("handoff:{sender}"),
                    tags: "handoff,squad".into(),
                    content: if artifacts.is_empty() { summary.into() } else { format!("{summary}\n\nArtefatos: {artifacts}") },
                    author: sender.into(),
                    updated_at: now_ms(),
                };
                core.db.save_memory(&entry)?;
                if !preview_url.is_empty() {
                    self.ui.emit(UiEvent::UiAction { workspace_id: workspace_id.into(), action: "openPreview".into(), payload: preview_url.into() });
                }
                self.ui.emit(UiEvent::UiAction {
                    workspace_id: workspace_id.into(),
                    action: "notify".into(),
                    payload: format!("Handoff entregue por {sender}."),
                });
                Ok(format!("Handoff de {sender} salvo na memória compartilhada{}.", if preview_url.is_empty() { "" } else { " e preview aberto" }))
            }
            "notify_user" => {
                self.ui.emit(UiEvent::UiAction { workspace_id: workspace_id.into(), action: "notify".into(), payload: s("message").into() });
                Ok("Notificação enviada.".into())
            }
            other => bail!("ferramenta desconhecida: {other}"),
        }
    }
}

impl Core {
    pub fn start(data_dir: PathBuf, ui: Arc<dyn Ui>) -> Result<Arc<Core>> {
        std::fs::create_dir_all(data_dir.join("agents"))?;
        let db = Db::open(&data_dir.join("turbocode.db")).context("não foi possível abrir o banco")?;
        let hub = Arc::new(Hub { ui, core: OnceLock::new() });
        let bus = Bus::new(db.setting("bus.alwaysConfirm")?.as_deref() == Some("1"));
        let weak = Arc::downgrade(&hub);
        let credentials = move |ticket: &str| weak.upgrade()?.core()?.credential(ticket);
        let mcp_url = bus::mcp::serve(bus.clone(), Arc::new(credentials))?;
        let core = Arc::new(Core {
            ptys: PtyManager::new(hub.clone()),
            chats: ChatManager::new(hub.clone()),
            catalog: RwLock::new(agents::load(&data_dir.join("agents"))),
            db,
            bus: bus.clone(),
            data_dir,
            auth: Default::default(),
            clones: Default::default(),
            remote: Default::default(),
            tickets: Default::default(),
            mcp_url,
            hub: hub.clone(),
        });
        let _ = hub.core.set(Arc::downgrade(&core));
        bus.start(hub);
        Ok(core)
    }

    pub fn reload_agents(&self) -> AgentCatalog {
        let cat = agents::load(&self.data_dir.join("agents"));
        *self.catalog.write().unwrap() = cat.clone();
        cat
    }

    pub fn agent(&self, id: &str) -> Option<AgentDef> {
        self.catalog.read().unwrap().agents.iter().find(|a| a.id == id).cloned()
    }

    fn require_agent(&self, id: &str) -> Result<AgentDef> {
        self.agent(id).ok_or_else(|| anyhow!("agente desconhecido: {id}"))
    }

    pub fn detect(&self) -> Vec<agents::Detection> {
        let defs = self.catalog.read().unwrap().agents.clone();
        let threads: Vec<_> = defs.into_iter().map(|d| std::thread::spawn(move || agents::detect(&d))).collect();
        threads.into_iter().filter_map(|t| t.join().ok()).collect()
    }

    pub fn root(&self, workspace_id: &str) -> Result<String> {
        Ok(self.db.workspace(workspace_id)?.ok_or_else(|| anyhow!("projeto não encontrado"))?.path)
    }

    pub fn create_profile(&self, agent_id: &str, name: &str, color: &str) -> Result<profiles::Profile> {
        profiles::create(&self.db, &self.data_dir.join("profiles"), &self.require_agent(agent_id)?, name, color)
    }

    // --- sessões ---

    pub fn sessions(&self, workspace_id: &str) -> Result<Vec<SessionInfo>> {
        Ok(self.db.sessions(workspace_id)?.into_iter().map(|r| self.info(r)).collect())
    }

    fn info(&self, record: SessionRecord) -> SessionInfo {
        SessionInfo { status: self.status(&record.id).unwrap_or(Status::Exited), record }
    }

    fn status(&self, id: &str) -> Option<Status> {
        self.ptys.status(id).or_else(|| self.chats.status(id))
    }

    fn is_running(&self, id: &str) -> bool {
        self.ptys.is_running(id) || self.chats.is_running(id)
    }

    pub fn create_session(&self, new: NewSession) -> Result<SessionInfo> {
        let terminal = new.agent_id == launch::TERMINAL;
        let def = if terminal { None } else { Some(self.require_agent(&new.agent_id)?) };
        let profile_id = match (&def, new.profile_id) {
            (None, _) => None,
            (Some(_), Some(p)) => Some(p),
            (Some(d), None) => Some(profiles::active(&self.db, &d.id, &new.workspace_id)?),
        };
        let shell = match new.shell {
            Some(s) => s,
            None => match self.db.setting(&format!("shell:{}", new.agent_id))? {
                Some(s) => s,
                None => def.as_ref().map_or("powershell".into(), |d| d.shell.clone()),
            },
        };
        let base = new.title.unwrap_or_else(|| def.as_ref().map_or("Terminal".into(), |d| d.name.clone()));
        // Nome único no projeto: é por ele que os agentes se chamam.
        let taken: Vec<String> = self.db.sessions(&new.workspace_id)?.into_iter().map(|s| s.title).collect();
        let title = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base} {n}")))
            .find(|t| !taken.iter().any(|x| x.eq_ignore_ascii_case(t)))
            .expect("sequência infinita");
        let can_choose_id = def.as_ref().is_some_and(|d| !d.resume.start_with_id.is_empty());
        let chat = match (def.as_ref().is_some_and(|d| d.chat.is_some()), new.chat) {
            (false, _) => false,
            (true, Some(chat)) => chat,
            (true, None) => self.db.setting(&format!("view:{}", new.agent_id))?.as_deref() != Some("terminal"),
        };
        let record = SessionRecord {
            id: uuid::Uuid::new_v4().to_string(),
            workspace_id: new.workspace_id,
            agent_id: new.agent_id,
            profile_id,
            shell,
            title,
            native_id: new.native_id.or_else(|| can_choose_id.then(|| uuid::Uuid::new_v4().to_string())),
            created_at: now_ms(),
            chat,
        };
        self.db.save_session(&record)?;
        Ok(self.info(record))
    }

    pub fn rename_session(&self, id: &str, title: &str) -> Result<()> {
        let mut s = self.record(id)?;
        let title = title.trim();
        ensure!(!title.is_empty(), "o nome não pode ficar vazio");
        let clash = self.db.sessions(&s.workspace_id)?.iter().any(|o| o.id != id && o.title.eq_ignore_ascii_case(title));
        ensure!(!clash, "já existe uma sessão chamada \"{title}\"");
        s.title = title.into();
        self.db.save_session(&s)
    }

    fn record(&self, id: &str) -> Result<SessionRecord> {
        self.db.session(id)?.ok_or_else(|| anyhow!("sessão não encontrada"))
    }

    pub fn start_session(&self, id: &str, mode: StartMode, cols: u16, rows: u16) -> Result<()> {
        if self.is_running(id) {
            return Ok(());
        }
        let rec = self.record(id)?;
        let cwd = self.root(&rec.workspace_id)?;
        ensure!(Path::new(&cwd).is_dir(), "a pasta do projeto não existe mais: {cwd}");
        if rec.chat && mode != StartMode::Login {
            return self.start_chat(rec, mode, cwd);
        }
        let mut env: Vec<(String, String)> =
            vec![("TERM".into(), "xterm-256color".into()), ("COLORTERM".into(), "truecolor".into())];
        let (cmd, env_remove, rules) = if rec.agent_id == launch::TERMINAL {
            (launch::terminal(&rec.shell, &cwd)?, vec![], StatusRules::default())
        } else {
            let def = self.require_agent(&rec.agent_id)?;
            let mut args = self.agent_args(&def, &rec, mode, &cwd, &mut env, None)?;
            env.extend(def.env.clone());
            let cmd = launch::agent(&rec.shell, &def.command, &std::mem::take(&mut args), &cwd)?;
            let compile = |list: &[String]| list.iter().filter_map(|p| Regex::new(p).ok()).collect();
            let rules = StatusRules { working: compile(&def.status.working), awaiting: compile(&def.status.awaiting) };
            (cmd, def.env_remove, rules)
        };
        if rec.shell == "wsl" {
            cross_to_wsl(&mut env);
        } else {
            env.extend(self.session_git_env(&rec.id, &cwd));
        }
        self.ptys.spawn(SpawnSpec {
            id: rec.id,
            program: cmd.program,
            args: cmd.args,
            cwd,
            env,
            env_remove,
            cols,
            rows,
            rules,
        })
    }

    fn start_chat(&self, rec: SessionRecord, mode: StartMode, cwd: String) -> Result<()> {
        let def = self.require_agent(&rec.agent_id)?;
        let chat = def.chat.clone().ok_or_else(|| anyhow!("{} só funciona no terminal", def.name))?;
        let mut env = vec![];
        let args = self.agent_args(&def, &rec, mode, &cwd, &mut env, Some(&chat))?;
        env.extend(def.env.clone());
        // Sem tela não há motivo para um shell no meio, a não ser quando a CLI mora no WSL.
        let shell = if rec.shell == "wsl" { "wsl" } else { "direct" };
        let cmd = launch::agent(shell, &def.command, &args, &cwd)?;
        // Agentes sem configuração própria de MCP recebem o servidor pelo protocolo.
        let own_mcp = !def.mcp.args.is_empty() || !def.mcp.env.is_empty();
        let token = env.iter().find(|(k, _)| k == bus::mcp::ENV_TOKEN).map(|(_, v)| v.clone());
        let mcp = token.filter(|_| !own_mcp).map(|t| (self.mcp_url.clone(), t));
        // Só o Claude não reenvia a conversa ao retomar.
        let history = match &rec.native_id {
            Some(id) if chat.protocol == "claude" => {
                self.with_source(&def, rec.profile_id.as_deref(), &cwd, |s| s.messages(id)).unwrap_or_default()
            }
            _ => vec![],
        };
        if shell == "wsl" {
            cross_to_wsl(&mut env);
        } else {
            env.extend(self.session_git_env(&rec.id, &cwd));
        }
        self.chats.spawn(ChatSpec {
            id: rec.id,
            protocol: chat.protocol,
            program: cmd.program,
            args: cmd.args,
            cwd,
            env,
            env_remove: def.env_remove,
            resume: rec.native_id,
            mcp,
            history,
        })
    }

    fn agent_args(
        &self,
        def: &AgentDef,
        rec: &SessionRecord,
        mode: StartMode,
        cwd: &str,
        env: &mut Vec<(String, String)>,
        chat: Option<&ChatDef>,
    ) -> Result<Vec<String>> {
        let profile = profiles::launch(&self.db, def, rec.profile_id.as_deref())?;
        env.extend(profile.env.clone());
        let mut args = profile.args;
        if mode == StartMode::Login && !def.login.args.is_empty() {
            args.extend(def.login.args.clone());
            return Ok(args);
        }
        if chat.is_none() {
            args.extend(def.args.clone());
        }

        let token = self.bus.register(&rec.id, &rec.workspace_id);
        env.push((bus::mcp::ENV_URL.into(), self.mcp_url.clone()));
        env.push((bus::mcp::ENV_TOKEN.into(), token.clone()));
        let mut file = String::new();
        if !def.mcp.file.is_empty() {
            let dir = self.data_dir.join("mcp");
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(format!("{}.json", def.id));
            // Sem token: o arquivo cita a variável de ambiente, que só a sessão tem.
            std::fs::write(&path, def.mcp.file.replace("{url}", &self.mcp_url))?;
            file = path.display().to_string();
        }
        let fill = |s: &String| s.replace("{url}", &self.mcp_url).replace("{token}", &token).replace("{file}", &file);
        args.extend(def.mcp.args.iter().map(fill));
        env.extend(def.mcp.env.iter().map(|(k, v)| (k.clone(), fill(v))));

        if let Some(chat) = chat {
            args.extend(chat.args.clone());
        }
        // Nos outros protocolos a conversa a retomar vai numa mensagem.
        if mode != StartMode::Login && chat.is_none_or(|c| c.protocol == "claude") {
            args.extend(self.resume_args(def, rec, mode, cwd)?);
        }
        Ok(args)
    }

    fn resume_args(&self, def: &AgentDef, rec: &SessionRecord, mode: StartMode, cwd: &str) -> Result<Vec<String>> {
        let with_id = |list: &[String], id: &str| list.iter().map(|a| a.replace("{id}", id)).collect();
        if let Some(id) = &rec.native_id {
            // Um id escolhido por nós só pode ser retomado se a conversa chegou a ser gravada.
            let unsaved = !def.resume.start_with_id.is_empty()
                && self.with_source(def, rec.profile_id.as_deref(), cwd, |s| Ok(!s.claude_exists(id)))?;
            let list = if unsaved { &def.resume.start_with_id } else { &def.resume.by_id };
            return Ok(with_id(list, id));
        }
        // "A última conversa" só é inequívoca quando há uma única sessão deste agente e conta.
        Ok(if mode == StartMode::Resume && self.is_only_one(rec)? { def.resume.last.clone() } else { vec![] })
    }

    fn is_only_one(&self, rec: &SessionRecord) -> Result<bool> {
        let all = self.db.sessions(&rec.workspace_id)?;
        Ok(all.iter().filter(|s| s.agent_id == rec.agent_id && s.profile_id == rec.profile_id).count() == 1)
    }

    /// Troca entre chat e terminal, parando o processo. A mesma conversa continua no outro modo.
    pub fn set_chat(&self, id: &str, chat: bool) -> Result<SessionInfo> {
        self.stop_and_wait(id);
        let mut rec = self.record(id)?;
        let def = self.require_agent(&rec.agent_id)?;
        ensure!(!chat || def.chat.is_some(), "{} só funciona no terminal", def.name);
        rec.chat = chat;
        if rec.native_id.is_none() && self.is_only_one(&rec)? {
            // No terminal a CLI não diz o id da conversa; a mais recente desde que a sessão nasceu é ela.
            let cwd = self.root(&rec.workspace_id)?;
            let list = self.with_source(&def, rec.profile_id.as_deref(), &cwd, |s| s.list()).unwrap_or_default();
            rec.native_id = list.into_iter().find(|c| c.updated_at >= rec.created_at).map(|c| c.id);
        }
        self.db.save_session(&rec)?;
        Ok(self.info(rec))
    }

    /// A conversa como está agora; parada, vem do histórico da CLI.
    pub fn chat_state(&self, id: &str) -> Result<ChatState> {
        let state = self.chats.state(id);
        if self.chats.is_running(id) || !state.items.is_empty() {
            return Ok(state);
        }
        let rec = self.record(id)?;
        let Some(native) = &rec.native_id else { return Ok(state) };
        let profile = rec.profile_id.as_deref().unwrap_or(profiles::SYSTEM);
        let messages = self.conversation(&rec.workspace_id, &rec.agent_id, profile, native).unwrap_or_default();
        let items = messages.into_iter().enumerate();
        let items = items.map(|(i, m)| ChatItem { id: format!("h{i}"), kind: m.role, text: m.text, tool: None }).collect();
        Ok(ChatState { items, ..state })
    }

    /// Mensagem escrita pelo usuário no chat.
    pub fn chat_prompt(&self, id: &str, text: &str) -> Result<()> {
        ensure!(!text.trim().is_empty(), "a mensagem está vazia");
        self.bus.human_input(id);
        self.chats.prompt(id, text)
    }

    pub fn chat_answer(&self, id: &str, answer: &Answer) -> Result<()> {
        self.chats.answer(id, answer)
    }

    /// Reabre a sessão com outra conta. A conversa anterior pertence à conta antiga, então começa outra.
    pub fn switch_session_profile(&self, id: &str, profile_id: &str) -> Result<SessionInfo> {
        let mut rec = self.record(id)?;
        self.stop_and_wait(id);
        self.chats.forget(id);
        let can_choose_id = self.agent(&rec.agent_id).is_some_and(|d| !d.resume.start_with_id.is_empty());
        rec.profile_id = Some(profile_id.into());
        rec.native_id = can_choose_id.then(|| uuid::Uuid::new_v4().to_string());
        self.db.save_session(&rec)?;
        Ok(self.info(rec))
    }

    fn kill(&self, id: &str) {
        self.ptys.kill(id);
        self.chats.kill(id);
    }

    pub fn stop_and_wait(&self, id: &str) {
        self.kill(id);
        for _ in 0..100 {
            if !self.is_running(id) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.bus.unregister(id);
    }

    pub fn remove_session(&self, id: &str) -> Result<()> {
        self.stop_and_wait(id);
        self.chats.forget(id);
        self.db.remove_session(id)
    }

    pub fn remove_workspace(&self, id: &str) -> Result<()> {
        for s in self.db.sessions(id)? {
            self.kill(&s.id);
            self.bus.unregister(&s.id);
        }
        self.db.remove_workspace(id)
    }

    /// Texto digitado pelo usuário no terminal.
    pub fn input(&self, id: &str, data: &str) -> Result<()> {
        if data.contains('\r') {
            self.bus.human_input(id);
        }
        self.ptys.write(id, data.as_bytes())
    }

    // --- histórico ---

    fn with_source<T>(
        &self,
        def: &AgentDef,
        profile_id: Option<&str>,
        cwd: &str,
        f: impl FnOnce(&Source) -> Result<T>,
    ) -> Result<T> {
        let h = def.history.clone().unwrap_or_default();
        let profile_id = profile_id.unwrap_or(profiles::SYSTEM);
        let dir = self.db.profiles()?.into_iter().find(|p| p.id == profile_id).and_then(|p| p.dir);
        f(&Source {
            def: &h,
            agent_id: &def.id,
            profile_id,
            profile_dir: dir.as_deref(),
            command: agents::find(&def.command),
            env: profiles::launch(&self.db, def, Some(profile_id))?.env,
            cwd,
        })
    }

    /// Conversas de todos os agentes e contas no projeto. Falhas de um agente não escondem os outros.
    pub fn history(&self, workspace_id: &str, query: &str, deep: bool) -> Result<(Vec<Conversation>, Vec<String>)> {
        let cwd = self.root(workspace_id)?;
        let defs = self.catalog.read().unwrap().agents.clone();
        let all_profiles = self.db.profiles()?;
        let mut jobs = vec![];
        for def in defs.iter().filter(|d| d.history.is_some()) {
            jobs.push((def, profiles::SYSTEM.to_string()));
            jobs.extend(all_profiles.iter().filter(|p| p.agent_id == def.id).map(|p| (def, p.id.clone())));
        }
        let (mut out, mut errors) = (vec![], vec![]);
        std::thread::scope(|scope| {
            let running: Vec<_> = jobs
                .iter()
                .map(|(def, pid)| {
                    let cwd = &cwd;
                    let task = scope.spawn(move || {
                        self.with_source(def, Some(pid), cwd, |src| {
                            if src.def.kind == "command" && src.command.is_none() {
                                return Ok(vec![]);
                            }
                            // Exportar cada conversa por comando seria lento demais para a busca profunda.
                            let deep = deep && src.def.kind != "command";
                            let mut list = src.list()?;
                            if !query.is_empty() {
                                list.retain(|c| history::matches(src, c, query, deep));
                            }
                            Ok(list)
                        })
                    });
                    (def, task)
                })
                .collect();
            for (def, task) in running {
                match task.join() {
                    Ok(Ok(list)) => out.extend(list),
                    Ok(Err(e)) => errors.push(format!("{}: {e:#}", def.name)),
                    Err(_) => errors.push(format!("{}: falha ao ler o histórico", def.name)),
                }
            }
        });
        out.sort_by_key(|c| -c.updated_at);
        Ok((out, errors))
    }

    pub fn conversation(&self, ws: &str, agent: &str, profile: &str, id: &str) -> Result<Vec<HistoryMessage>> {
        let cwd = self.root(ws)?;
        self.with_source(&self.require_agent(agent)?, Some(profile), &cwd, |s| s.messages(id))
    }

    /// Registra o servidor MCP na configuração da própria CLI, quando ela não aceita por sessão.
    pub fn register_mcp(&self, agent_id: &str) -> Result<()> {
        let def = self.require_agent(agent_id)?;
        ensure!(!def.mcp.register.is_empty(), "{} não precisa de registro", def.name);
        let exe = std::env::current_exe()?.display().to_string();
        let path = agents::find(&def.command).ok_or_else(|| anyhow!("{} não está instalado", def.name))?;
        let mut cmd = Command::new(path);
        cmd.args(def.mcp.register.iter().map(|a| a.replace("{exe}", &exe)));
        agents::run_with_timeout(&mut cmd, Duration::from_secs(20))
            .ok_or_else(|| anyhow!("a CLI recusou o registro"))?;
        self.db.set_setting(&format!("mcp.registered:{agent_id}"), Some("1"))
    }

    pub fn shutdown(&self) {
        self.remote.stop();
        self.ptys.kill_all();
        self.chats.kill_all();
    }

    pub fn emit(&self, event: UiEvent) {
        self.hub.ui.emit(event);
    }
}

/// Só as variáveis listadas em WSLENV atravessam; /p converte C:\ em /mnt/c.
fn cross_to_wsl(env: &mut Vec<(String, String)>) {
    let path = |v: &str| v.get(1..3) == Some(":\\");
    let list: Vec<String> = env.iter().map(|(k, v)| if path(v) { format!("{k}/p") } else { k.clone() }).collect();
    env.push(("WSLENV".into(), list.join(":")));
}
