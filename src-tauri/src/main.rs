//! Camada fina: comandos do Tauri que só repassam para `core_lib`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use core_lib::agents::{AgentCatalog, Detection, ShellInfo};
use core_lib::bus::BusEntry;
use core_lib::chat::model::{Answer, ChatState};
use core_lib::git::{self, GitBranches, GitDiff, GitStatus};
use core_lib::profiles::{self, Profile};
use core_lib::workspace::history::{Conversation, HistoryMessage};
use core_lib::workspace::{self, FileContent, FileEntry, SearchHit, Workspace};
use core_lib::{agents, bus, Core, NewSession, SessionInfo, StartMode, Ui, UiEvent};
use std::sync::Arc;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter, Manager, State};

type App<'a> = State<'a, Arc<Core>>;
type Res<T> = Result<T, String>;

fn e(err: anyhow::Error) -> String {
    format!("{err:#}")
}

/// Executa fora da thread da interface.
async fn bg<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|x| x.to_string())?.map_err(e)
}

struct TauriUi(AppHandle);

impl Ui for TauriUi {
    fn emit(&self, event: UiEvent) {
        let _ = self.0.emit("core", event);
    }
}

// --- abas ---

#[tauri::command]
fn workspaces(app: App) -> Res<Vec<Workspace>> {
    app.db.workspaces().map_err(e)
}

#[tauri::command]
fn add_workspace(app: App, path: String) -> Res<Workspace> {
    let w = workspace::new_workspace(&path).map_err(e)?;
    app.db.add_workspace(&w).map_err(e)?;
    Ok(w)
}

#[tauri::command]
fn remove_workspace(app: App, id: String) -> Res<()> {
    app.remove_workspace(&id).map_err(e)
}

#[tauri::command]
fn reorder_workspaces(app: App, ids: Vec<String>) -> Res<()> {
    app.db.reorder_workspaces(&ids).map_err(e)
}

#[tauri::command]
fn save_ui_state(app: App, id: String, state: String) -> Res<()> {
    app.db.save_ui_state(&id, &state).map_err(e)
}

#[tauri::command]
fn setting(app: App, key: String) -> Res<Option<String>> {
    app.db.setting(&key).map_err(e)
}

#[tauri::command]
fn set_setting(app: App, key: String, value: Option<String>) -> Res<()> {
    if key == "bus.alwaysConfirm" {
        app.bus.set_always_confirm(value.as_deref() == Some("1"));
    }
    app.db.set_setting(&key, value.as_deref()).map_err(e)
}

// --- agentes ---

#[tauri::command]
fn agent_catalog(app: App) -> AgentCatalog {
    app.reload_agents()
}

#[tauri::command]
async fn detect_agents(app: App<'_>) -> Res<Vec<Detection>> {
    let core = app.inner().clone();
    bg(move || Ok(core.detect())).await
}

#[tauri::command]
async fn shells() -> Res<Vec<ShellInfo>> {
    bg(|| Ok(agents::shells())).await
}

#[tauri::command]
fn agents_dir(app: App) -> String {
    app.data_dir.join("agents").display().to_string()
}

#[tauri::command]
async fn register_mcp(app: App<'_>, agent_id: String) -> Res<()> {
    let core = app.inner().clone();
    bg(move || core.register_mcp(&agent_id)).await
}

// --- perfis ---

#[tauri::command]
fn list_profiles(app: App) -> Res<Vec<Profile>> {
    app.db.profiles().map_err(e)
}

#[tauri::command]
fn create_profile(app: App, agent_id: String, name: String, color: String) -> Res<Profile> {
    app.create_profile(&agent_id, &name, &color).map_err(e)
}

#[tauri::command]
fn update_profile(app: App, profile: Profile) -> Res<()> {
    app.db.save_profile(&profile).map_err(e)
}

#[tauri::command]
fn remove_profile(app: App, id: String) -> Res<()> {
    app.db.remove_profile(&id).map_err(e)
}

#[tauri::command]
fn set_active_profile(app: App, agent_id: String, workspace_id: Option<String>, profile_id: Option<String>) -> Res<()> {
    profiles::set_active(&app.db, &agent_id, workspace_id.as_deref(), profile_id.as_deref()).map_err(e)
}

// --- sessões ---

#[tauri::command]
fn sessions(app: App, workspace_id: String) -> Res<Vec<SessionInfo>> {
    app.sessions(&workspace_id).map_err(e)
}

#[tauri::command]
fn create_session(app: App, new: NewSession) -> Res<SessionInfo> {
    app.create_session(new).map_err(e)
}

#[tauri::command]
async fn start_session(app: App<'_>, id: String, mode: StartMode, cols: u16, rows: u16) -> Res<()> {
    let core = app.inner().clone();
    bg(move || core.start_session(&id, mode, cols, rows)).await
}

#[tauri::command]
fn rename_session(app: App, id: String, title: String) -> Res<()> {
    app.rename_session(&id, &title).map_err(e)
}

#[tauri::command]
async fn switch_session_profile(app: App<'_>, id: String, profile_id: String) -> Res<SessionInfo> {
    let core = app.inner().clone();
    bg(move || core.switch_session_profile(&id, &profile_id)).await
}

#[tauri::command]
async fn stop_session(app: App<'_>, id: String) -> Res<()> {
    let core = app.inner().clone();
    bg(move || {
        core.stop_and_wait(&id);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn remove_session(app: App<'_>, id: String) -> Res<()> {
    let core = app.inner().clone();
    bg(move || core.remove_session(&id)).await
}

#[tauri::command]
fn attach_session(app: App, id: String, output: Channel<InvokeResponseBody>) -> Res<()> {
    let sink = move |data: &[u8]| output.send(InvokeResponseBody::Raw(data.to_vec())).is_ok();
    app.ptys.attach(&id, Box::new(sink)).map_err(e)
}

#[tauri::command]
fn detach_session(app: App, id: String) {
    app.ptys.detach(&id);
}

#[tauri::command]
fn session_input(app: App, id: String, data: String) -> Res<()> {
    app.input(&id, &data).map_err(e)
}

#[tauri::command]
fn resize_session(app: App, id: String, cols: u16, rows: u16) -> Res<()> {
    app.ptys.resize(&id, cols, rows).map_err(e)
}

// --- chat ---

#[tauri::command]
async fn set_chat(app: App<'_>, id: String, chat: bool) -> Res<SessionInfo> {
    let core = app.inner().clone();
    bg(move || core.set_chat(&id, chat)).await
}

#[tauri::command]
async fn chat_state(app: App<'_>, id: String) -> Res<ChatState> {
    let core = app.inner().clone();
    bg(move || core.chat_state(&id)).await
}

#[tauri::command]
fn chat_prompt(app: App, id: String, text: String) -> Res<()> {
    app.chat_prompt(&id, &text).map_err(e)
}

#[tauri::command]
fn chat_unqueue(app: App, id: String, index: usize) -> Res<()> {
    app.chats.unqueue(&id, index).map_err(e)
}

#[tauri::command]
fn chat_interrupt(app: App, id: String) -> Res<()> {
    app.chats.interrupt(&id).map_err(e)
}

#[tauri::command]
fn chat_answer(app: App, id: String, answer: Answer) -> Res<()> {
    app.chat_answer(&id, &answer).map_err(e)
}

#[tauri::command]
fn chat_option(app: App, id: String, option: String, value: String) -> Res<()> {
    app.chats.set_option(&id, &option, &value).map_err(e)
}

// --- barramento ---

#[tauri::command]
fn bus_log(app: App, workspace_id: String) -> Res<Vec<BusEntry>> {
    app.db.bus_log(&workspace_id).map_err(e)
}

#[tauri::command]
fn resolve_confirm(app: App, message_id: u32, allow: bool) -> Res<()> {
    app.bus.resolve_confirm(message_id, allow).map_err(e)
}

// --- histórico ---

#[tauri::command]
async fn history(app: App<'_>, workspace_id: String, query: String, deep: bool) -> Res<(Vec<Conversation>, Vec<String>)> {
    let core = app.inner().clone();
    bg(move || core.history(&workspace_id, query.trim(), deep)).await
}

#[tauri::command]
async fn conversation(app: App<'_>, workspace_id: String, agent_id: String, profile_id: String, id: String) -> Res<Vec<HistoryMessage>> {
    let core = app.inner().clone();
    bg(move || core.conversation(&workspace_id, &agent_id, &profile_id, &id)).await
}

// --- arquivos e git: todos recebem o id da aba e trabalham na pasta dela ---

macro_rules! in_workspace {
    ($($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = |$root:ident| $body:expr;)*) => {$(
        #[tauri::command]
        async fn $name(app: App<'_>, workspace_id: String $(, $arg: $ty)*) -> Res<$ret> {
            let core = app.inner().clone();
            bg(move || {
                let root = core.root(&workspace_id)?;
                let $root = root.as_str();
                $body
            })
            .await
        }
    )*};
}

in_workspace! {
    list_dir(path: String) -> Vec<FileEntry> = |root| workspace::list_dir(root, &path);
    read_file(path: String) -> FileContent = |root| workspace::read_file(root, &path);
    write_file(path: String, text: String, expected: Option<i64>) -> i64 = |root| workspace::write_file(root, &path, &text, expected);
    stat_files(paths: Vec<String>) -> Vec<i64> = |root| Ok(workspace::stat(root, &paths));
    create_entry(path: String, dir: bool) -> () = |root| workspace::create(root, &path, dir);
    rename_entry(from: String, to: String) -> () = |root| workspace::rename(root, &from, &to);
    recycle_entry(path: String) -> () = |root| workspace::recycle(root, &path);
    search_files(query: String, regex: bool, case: bool) -> Vec<SearchHit> = |root| workspace::search(root, &query, regex, case);
    git_status() -> GitStatus = |root| git::status(root);
    git_init() -> () = |root| git::init(root);
    git_stage(paths: Vec<String>) -> () = |root| git::stage(root, &paths);
    git_unstage(paths: Vec<String>) -> () = |root| git::unstage(root, &paths);
    git_discard(path: String, untracked: bool) -> () = |root| git::discard(root, &path, untracked);
    git_commit(message: String) -> () = |root| git::commit(root, &message);
    git_diff(path: String, old_path: Option<String>, staged: bool) -> GitDiff = |root| git::diff(root, &path, old_path.as_deref(), staged);
    git_branches() -> GitBranches = |root| git::branches(root);
    git_switch(branch: String, create: bool) -> () = |root| git::switch(root, &branch, create);
    git_push() -> () = |root| git::push(root);
    git_pull() -> () = |root| git::pull(root);
}

fn main() {
    if std::env::args().any(|a| a == "--mcp-stdio") {
        return bus::mcp::stdio_bridge();
    }
    // EPM_DATA_DIR separa os dados (usado nos testes e para rodar uma segunda cópia).
    let data_override = std::env::var_os("EPM_DATA_DIR").map(std::path::PathBuf::from);
    let mut builder = tauri::Builder::default();
    if data_override.is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }));
    }
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let dir = match data_override {
                Some(d) => d,
                None => app.path().app_data_dir()?,
            };
            app.manage(Core::start(dir, Arc::new(TauriUi(app.handle().clone())))?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            workspaces, add_workspace, remove_workspace, reorder_workspaces, save_ui_state, setting, set_setting,
            agent_catalog, detect_agents, shells, agents_dir, register_mcp,
            list_profiles, create_profile, update_profile, remove_profile, set_active_profile,
            sessions, create_session, start_session, rename_session, switch_session_profile, stop_session,
            remove_session, attach_session, detach_session, session_input, resize_session,
            set_chat, chat_state, chat_prompt, chat_unqueue, chat_interrupt, chat_answer, chat_option,
            bus_log, resolve_confirm, history, conversation,
            list_dir, read_file, write_file, stat_files, create_entry, rename_entry, recycle_entry, search_files,
            git_status, git_init, git_stage, git_unstage, git_discard, git_commit, git_diff, git_branches,
            git_switch, git_push, git_pull,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o EditorProMax");
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            if let Some(core) = app.try_state::<Arc<Core>>() {
                core.shutdown();
            }
        }
    });
}
