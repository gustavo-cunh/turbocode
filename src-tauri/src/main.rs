//! Camada fina: comandos do Tauri que só repassam para `core_lib`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser_window;

use core_lib::agents::{AgentCatalog, Detection, ShellInfo};
use core_lib::browser::{BrowserState, Device, LogLine, Rect};
use core_lib::bus::BusEntry;
use core_lib::chat::model::{Answer, ChatState};
use core_lib::db::{MemoryEntry, ProfileLimit, PromptItem, SkillItem, UsageSummary};
use core_lib::git::lines::{self, Conflicts, Lines};
use core_lib::git::versions::{self, Backup, Change, ChangeRef, Kept, Message, Version};
use core_lib::git::{self, GitBranches, GitDiff, GitStatus};
use core_lib::github::api::{NewRepo, PullRequest, Repo, RepoPage};
use core_lib::github::auth::LoginCode;
use core_lib::github::{self, GhAccount};
use core_lib::processes::ProcessInfo;
use core_lib::profiles::{self, Profile};
use core_lib::projects::{self, CloneRequest, GhState, ProjectState, PullsView};
use core_lib::remote::RemoteStatus;
use core_lib::updates::{self, CliUpdate};
use core_lib::workspace::history::{Conversation, HistoryMessage};
use core_lib::workspace::{self, FileContent, FileEntry, SearchHit, Workspace};
use core_lib::{agents, bus, AgentCommand, Core, NewSession, SessionInfo, StartMode, Ui, UiEvent};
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
async fn remove_workspace(app: App<'_>, id: String) -> Res<()> {
    let core = app.inner().clone();
    bg(move || core.remove_workspace(&id)).await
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
fn session_task(app: App, id: String, text: String) -> Res<()> {
    app.user_task(&id, &text).map_err(e)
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
    list_all_files() -> Vec<String> = |root| workspace::list_all_files(root);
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
    save_version(paths: Vec<String>, title: String, description: String) -> () = |root| versions::save(root, &paths, &title, &description);
    undo_version() -> Message = |root| versions::undo(root);
    discard_changes(changes: Vec<ChangeRef>) -> () = |root| versions::discard_safely(root, &changes);
    discard_backups() -> Vec<Backup> = |root| versions::backups(root);
    restore_backup(id: String) -> () = |root| versions::restore_backup(root, &id);
    keep_changes() -> () = |root| versions::keep(root);
    kept_changes() -> Vec<Kept> = |root| versions::kept(root);
    restore_kept(id: String) -> () = |root| versions::restore_kept(root, &id);
    version_history(skip: u32) -> Vec<Version> = |root| versions::history(root, skip);
    version_files(id: String) -> Vec<Change> = |root| versions::version_files(root, &id);
    version_diff(id: String, path: String, old_path: Option<String>) -> GitDiff = |root| versions::version_diff(root, &id, &path, old_path.as_deref());
    change_diff(path: String, old_path: Option<String>) -> GitDiff = |root| versions::change_diff(root, &path, old_path.as_deref());
    go_back(id: String) -> () = |root| versions::go_back(root, &id);
    lines_list() -> Lines = |root| lines::lines(root);
    change_line(name: String, create: bool, set_aside: bool) -> String = |root| lines::change_line(root, &name, create, set_aside);
    delete_line(name: String, force: bool) -> () = |root| lines::delete_line(root, &name, force);
    join_line(name: String) -> () = |root| lines::join(root, &name);
    conflict_list() -> Conflicts = |root| lines::conflicts(root);
    conflict_diff(path: String) -> GitDiff = |root| lines::conflict_diff(root, &path);
    resolve_conflict(path: String, how: String) -> () = |root| lines::resolve_conflict(root, &path, &how);
    conclude_conflict() -> () = |root| lines::conclude(root);
    cancel_join() -> () = |root| lines::cancel_join(root);
}

// --- GitHub ---

macro_rules! github {
    ($($name:ident($($arg:ident: $ty:ty),*) -> $ret:ty = |$core:ident| $body:expr;)*) => {$(
        #[tauri::command]
        async fn $name(app: App<'_> $(, $arg: $ty)*) -> Res<$ret> {
            let $core = app.inner().clone();
            bg(move || $body).await
        }
    )*};
}

github! {
    gh_state() -> GhState = |core| core.gh_state();
    gh_set_client_id(client_id: String) -> () = |core| github::auth::set_client_id(&core.db, &client_id);
    gh_login_start() -> LoginCode = |core| core.auth.start(&core.db);
    gh_login_finish() -> GhAccount = |core| core.auth.finish(&core.db);
    gh_login_cancel() -> () = |core| { core.auth.cancel(); Ok(()) };
    gh_update_account(account: GhAccount) -> () = |core| core.update_account(account);
    gh_remove_account(id: u64) -> bool = |core| core.remove_gh_account(id);
    gh_repos(account: u64, page: u32) -> RepoPage = |core| core.repos(account, page);
    gh_repo(account: u64, link: String) -> Repo = |core| core.repo(account, &link);
    gh_fork(account: u64, slug: String) -> Repo = |core| core.fork(account, &slug);
    gh_clone(args: CloneRequest) -> String = |core| core.clone_repo(args);
    gh_cancel_clone(id: String) -> () = |core| { core.clones.cancel(&id); Ok(()) };
    install_git() -> () = |_core| projects::install_git();
    project_state(workspace_id: String) -> ProjectState = |core| core.project_state(&workspace_id);
    project_account(workspace_id: String, account: Option<u64>) -> () = |core| core.set_project_account(&core.root(&workspace_id)?, account);
    project_fetch(workspace_id: String) -> () = |core| core.with_git(&workspace_id, lines::fetch);
    project_update(workspace_id: String, rebase: bool) -> () = |core| core.with_git(&workspace_id, |root, env| lines::update(root, env, rebase));
    project_send(workspace_id: String) -> () = |core| core.with_git(&workspace_id, lines::send);
    project_publish(workspace_id: String, account: u64, repo: NewRepo) -> () = |core| core.publish(&workspace_id, account, repo);
    project_pulls(workspace_id: String) -> PullsView = |core| core.pulls(&workspace_id);
    project_create_pull(workspace_id: String, title: String, body: String, base: String) -> PullRequest = |core| core.create_pull(&workspace_id, &title, &body, &base);
}

// --- navegador embutido ---

github! {
    browser_open(id: String, url: String) -> () = |core| core.browser.open(&id, &core.data_dir, &url);
    browser_state(id: String) -> Option<BrowserState> = |core| Ok(core.browser.state(&id));
    browser_place(id: String, rect: Option<Rect>, scale: f64) -> () = |core| core.browser.place(&id, rect, scale);
    browser_device(id: String, device: Device) -> () = |core| core.browser.set_device(&id, device);
    browser_go(id: String, to: String) -> () = |core| core.browser.go(&id, &to);
    browser_logs(id: String) -> Vec<LogLine> = |core| Ok(core.browser.logs(&id));
    browser_clear_logs(id: String) -> () = |core| { core.browser.clear_logs(&id); Ok(()) };
    browser_picture(id: String) -> String = |core| core.browser.picture(&id, false);
    browser_devtools(id: String) -> () = |core| core.browser.devtools(&id);
    browser_close(id: String) -> () = |core| { core.browser.close(&id); Ok(()) };
    browser_forget(id: String) -> () = |core| core.browser.forget(&id, &core.data_dir);
    agent_commands(workspace_id: String) -> Vec<AgentCommand> = |core| core.agent_commands(&workspace_id);
}

// --- custos, prompts, processos e atualizações ---

#[tauri::command]
fn usage_summary(app: App, period_days: u32) -> Res<UsageSummary> {
    app.db.usage_summary(period_days).map_err(e)
}

#[tauri::command]
fn set_profile_limit(app: App, limit: ProfileLimit) -> Res<()> {
    app.db.set_profile_limit(&limit).map_err(e)
}

#[tauri::command]
fn clear_usage_log(app: App) -> Res<()> {
    app.db.clear_usage_log().map_err(e)
}

#[tauri::command]
fn list_prompts(app: App, workspace_id: Option<String>) -> Res<Vec<PromptItem>> {
    app.db.list_prompts(workspace_id.as_deref()).map_err(e)
}

#[tauri::command]
fn save_prompt(app: App, prompt: PromptItem) -> Res<()> {
    app.db.save_prompt(&prompt).map_err(e)
}

#[tauri::command]
fn delete_prompt(app: App, id: String) -> Res<()> {
    app.db.delete_prompt(&id).map_err(e)
}

#[tauri::command]
async fn list_processes(app: App<'_>, workspace_id: Option<String>) -> Res<Vec<ProcessInfo>> {
    let core = app.inner().clone();
    bg(move || core.processes(workspace_id.as_deref())).await
}

#[tauri::command]
async fn kill_process(app: App<'_>, pid: u32) -> Res<()> {
    let core = app.inner().clone();
    bg(move || core.kill_process(pid)).await
}

#[tauri::command]
fn app_version() -> String {
    updates::app_version()
}

#[tauri::command]
async fn check_cli_updates(app: App<'_>) -> Res<Vec<CliUpdate>> {
    let core = app.inner().clone();
    bg(move || {
        let defs = core.reload_agents().agents;
        let dets = core.detect();
        Ok(updates::check_cli_updates(&defs, &dets))
    })
    .await
}

// --- memória compartilhada, skills e controle remoto ---

#[tauri::command]
fn list_memory(app: App, workspace_id: Option<String>, query: Option<String>) -> Res<Vec<MemoryEntry>> {
    app.db.list_memory(workspace_id.as_deref(), query.as_deref()).map_err(e)
}

#[tauri::command]
fn save_memory(app: App, entry: MemoryEntry) -> Res<()> {
    app.db.save_memory(&entry).map_err(e)
}

#[tauri::command]
fn delete_memory(app: App, id: String) -> Res<()> {
    app.db.delete_memory(&id).map_err(e)
}

#[tauri::command]
fn list_skills(app: App) -> Res<Vec<SkillItem>> {
    app.db.list_skills().map_err(e)
}

#[tauri::command]
fn save_skill(app: App, skill: SkillItem) -> Res<()> {
    app.db.save_skill(&skill).map_err(e)
}

#[tauri::command]
fn delete_skill(app: App, id: String) -> Res<()> {
    app.db.delete_skill(&id).map_err(e)
}

#[tauri::command]
fn remote_status(app: App) -> RemoteStatus {
    app.remote.status()
}

#[tauri::command]
fn remote_start(app: App, port: u16, lan: bool) -> Res<RemoteStatus> {
    app.remote.start(app.inner().clone(), port, lan).map_err(e)
}

#[tauri::command]
fn remote_stop(app: App) {
    app.remote.stop()
}

fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--git-credential") {
        return git::credentials::helper(&args.next().unwrap_or_default());
    }
    if std::env::args().any(|a| a == "--mcp-stdio") {
        return bus::mcp::stdio_bridge();
    }
    // Quem abre o app pode ter desligado o Ctrl+C, e isso passaria para os terminais daqui.
    core_lib::pty::restore_ctrl_c();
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
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let dir = match data_override {
                Some(d) => d,
                None => app.path().app_data_dir()?,
            };
            let core = Core::start(dir, Arc::new(TauriUi(app.handle().clone())))?;
            core.browser.set_engine(Box::new(browser_window::Native(app.handle().clone())));
            app.manage(core);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            workspaces, add_workspace, remove_workspace, reorder_workspaces, save_ui_state, setting, set_setting,
            agent_catalog, detect_agents, shells, agents_dir, register_mcp,
            list_profiles, create_profile, update_profile, remove_profile, set_active_profile,
            sessions, create_session, start_session, rename_session, switch_session_profile, stop_session,
            remove_session, attach_session, detach_session, session_input, resize_session,
            set_chat, chat_state, chat_prompt, chat_unqueue, session_task, chat_interrupt, chat_answer, chat_option,
            bus_log, resolve_confirm, history, conversation,
            list_dir, list_all_files, read_file, write_file, stat_files, create_entry, rename_entry, recycle_entry, search_files,
            git_status, git_init, git_stage, git_unstage, git_discard, git_commit, git_diff, git_branches,
            git_switch,
            save_version, undo_version, discard_changes, discard_backups, restore_backup, keep_changes, kept_changes,
            restore_kept, version_history, version_files, version_diff, change_diff, go_back, lines_list, change_line,
            delete_line, join_line, conflict_list, conflict_diff, resolve_conflict, conclude_conflict, cancel_join,
            gh_state, gh_set_client_id, gh_login_start, gh_login_finish, gh_login_cancel, gh_update_account,
            gh_remove_account, gh_repos, gh_repo, gh_fork, gh_clone, gh_cancel_clone, install_git, project_state,
            project_account, project_fetch, project_update, project_send, project_publish, project_pulls,
            project_create_pull,
            usage_summary, set_profile_limit, clear_usage_log,
            list_prompts, save_prompt, delete_prompt,
            list_processes, kill_process,
            app_version, check_cli_updates,
            browser_open, browser_state, browser_place, browser_device, browser_go, browser_logs, browser_clear_logs,
            browser_picture, browser_devtools, browser_close, browser_forget, agent_commands,
            list_memory, save_memory, delete_memory,
            list_skills, save_skill, delete_skill,
            remote_status, remote_start, remote_stop,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o TurboCode");
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            browser_window::close_all();
            if let Some(core) = app.try_state::<Arc<Core>>() {
                core.shutdown();
            }
        }
    });
}
