// Única porta de saída para o backend. Os nomes espelham os comandos em src-tauri/src/main.rs.
import { Channel, invoke } from '@tauri-apps/api/core'
import type {
  AgentCatalog, AgentCommand, Answer, Backup, BrowserState, BusEntry, Change, ChangeRef, ChatState, CliUpdate, CloneRequest, Conflicts,
  Conversation, Detection, Device,
  FileContent, FileEntry, GhAccount, GhState, GitBranches, GitDiff, GitStatus, HistoryMessage, Kept, Lines, LogLine, LoginCode, MemoryEntry, Message,
  NewRepo, NewSession, ProcessInfo, Profile, ProfileLimit, ProjectState, PromptItem, PullRequest, PullsView, Rect, RemoteStatus, Repo, RepoPage,
  SearchHit, SessionInfo, ShellInfo, SkillItem, StartMode, UsageSummary, Version, Workspace,
} from './types'

export const api = {
  workspaces: () => invoke<Workspace[]>('workspaces'),
  addWorkspace: (path: string) => invoke<Workspace>('add_workspace', { path }),
  removeWorkspace: (id: string) => invoke<void>('remove_workspace', { id }),
  reorderWorkspaces: (ids: string[]) => invoke<void>('reorder_workspaces', { ids }),
  saveUiState: (id: string, state: string) => invoke<void>('save_ui_state', { id, state }),
  setting: (key: string) => invoke<string | null>('setting', { key }),
  setSetting: (key: string, value: string | null) => invoke<void>('set_setting', { key, value }),

  agentCatalog: () => invoke<AgentCatalog>('agent_catalog'),
  detectAgents: () => invoke<Detection[]>('detect_agents'),
  shells: () => invoke<ShellInfo[]>('shells'),
  agentsDir: () => invoke<string>('agents_dir'),
  registerMcp: (agentId: string) => invoke<void>('register_mcp', { agentId }),

  profiles: () => invoke<Profile[]>('list_profiles'),
  createProfile: (agentId: string, name: string, color: string) =>
    invoke<Profile>('create_profile', { agentId, name, color }),
  updateProfile: (profile: Profile) => invoke<void>('update_profile', { profile }),
  removeProfile: (id: string) => invoke<void>('remove_profile', { id }),
  setActiveProfile: (agentId: string, workspaceId: string | null, profileId: string | null) =>
    invoke<void>('set_active_profile', { agentId, workspaceId, profileId }),

  sessions: (workspaceId: string) => invoke<SessionInfo[]>('sessions', { workspaceId }),
  createSession: (s: Partial<NewSession> & Pick<NewSession, 'workspaceId' | 'agentId'>) =>
    invoke<SessionInfo>('create_session', {
      new: { profileId: null, shell: null, nativeId: null, title: null, chat: null, ...s },
    }),
  startSession: (id: string, mode: StartMode, cols: number, rows: number) =>
    invoke<void>('start_session', { id, mode, cols, rows }),
  renameSession: (id: string, title: string) => invoke<void>('rename_session', { id, title }),
  switchSessionProfile: (id: string, profileId: string) =>
    invoke<SessionInfo>('switch_session_profile', { id, profileId }),
  stopSession: (id: string) => invoke<void>('stop_session', { id }),
  removeSession: (id: string) => invoke<void>('remove_session', { id }),
  attachSession: (id: string, onData: (data: Uint8Array) => void) => {
    const output = new Channel<ArrayBuffer>()
    output.onmessage = (b) => onData(new Uint8Array(b))
    return invoke<void>('attach_session', { id, output })
  },
  detachSession: (id: string) => invoke<void>('detach_session', { id }),
  sessionInput: (id: string, data: string) => invoke<void>('session_input', { id, data }),
  /** Tarefa para um agente que pode ainda estar abrindo ou ocupado: chega quando ele puder receber. */
  sessionTask: (id: string, text: string) => invoke<void>('session_task', { id, text }),
  resizeSession: (id: string, cols: number, rows: number) => invoke<void>('resize_session', { id, cols, rows }),

  setChat: (id: string, chat: boolean) => invoke<SessionInfo>('set_chat', { id, chat }),
  chat: {
    state: (id: string) => invoke<ChatState>('chat_state', { id }),
    prompt: (id: string, text: string) => invoke<void>('chat_prompt', { id, text }),
    unqueue: (id: string, index: number) => invoke<void>('chat_unqueue', { id, index }),
    interrupt: (id: string) => invoke<void>('chat_interrupt', { id }),
    answer: (id: string, answer: Answer) => invoke<void>('chat_answer', { id, answer }),
    option: (id: string, option: string, value: string) => invoke<void>('chat_option', { id, option, value }),
  },

  /** O navegador embutido de um projeto. A página é uma janela nativa; `place` diz onde ela fica. */
  browser: {
    state: (id: string) => invoke<BrowserState | null>('browser_state', { id }),
    open: (id: string, url: string) => invoke<void>('browser_open', { id, url }),
    place: (id: string, rect: Rect | null, scale: number) => invoke<void>('browser_place', { id, rect, scale }),
    device: (id: string, device: Device) => invoke<void>('browser_device', { id, device }),
    go: (id: string, to: 'back' | 'forward' | 'reload') => invoke<void>('browser_go', { id, to }),
    logs: (id: string) => invoke<LogLine[]>('browser_logs', { id }),
    clearLogs: (id: string) => invoke<void>('browser_clear_logs', { id }),
    picture: (id: string) => invoke<string>('browser_picture', { id }),
    devtools: (id: string) => invoke<void>('browser_devtools', { id }),
    close: (id: string) => invoke<void>('browser_close', { id }),
    forget: (id: string) => invoke<void>('browser_forget', { id }),
  },
  agentCommands: (workspaceId: string) => invoke<AgentCommand[]>('agent_commands', { workspaceId }),

  busLog: (workspaceId: string) => invoke<BusEntry[]>('bus_log', { workspaceId }),
  resolveConfirm: (messageId: number, allow: boolean) => invoke<void>('resolve_confirm', { messageId, allow }),

  history: (workspaceId: string, query: string, deep: boolean) =>
    invoke<[Conversation[], string[]]>('history', { workspaceId, query, deep }),
  conversation: (workspaceId: string, c: Conversation) =>
    invoke<HistoryMessage[]>('conversation', { workspaceId, agentId: c.agentId, profileId: c.profileId, id: c.id }),

  usageSummary: (periodDays: number) => invoke<UsageSummary>('usage_summary', { periodDays }),
  setProfileLimit: (limit: ProfileLimit) => invoke<void>('set_profile_limit', { limit }),
  clearUsageLog: () => invoke<void>('clear_usage_log'),

  listPrompts: (workspaceId: string | null) => invoke<PromptItem[]>('list_prompts', { workspaceId }),
  savePrompt: (prompt: PromptItem) => invoke<void>('save_prompt', { prompt }),
  deletePrompt: (id: string) => invoke<void>('delete_prompt', { id }),

  listProcesses: (workspaceId: string | null) => invoke<ProcessInfo[]>('list_processes', { workspaceId }),
  killProcess: (pid: number) => invoke<void>('kill_process', { pid }),

  appVersion: () => invoke<string>('app_version'),
  checkCliUpdates: () => invoke<CliUpdate[]>('check_cli_updates'),

  listMemory: (workspaceId: string | null, query: string | null = null) =>
    invoke<MemoryEntry[]>('list_memory', { workspaceId, query }),
  saveMemory: (entry: MemoryEntry) => invoke<void>('save_memory', { entry }),
  deleteMemory: (id: string) => invoke<void>('delete_memory', { id }),

  listSkills: () => invoke<SkillItem[]>('list_skills'),
  saveSkill: (skill: SkillItem) => invoke<void>('save_skill', { skill }),
  deleteSkill: (id: string) => invoke<void>('delete_skill', { id }),

  remoteStatus: () => invoke<RemoteStatus>('remote_status'),
  remoteStart: (port: number, lan: boolean) => invoke<RemoteStatus>('remote_start', { port, lan }),
  remoteStop: () => invoke<void>('remote_stop'),
}

/** Contas e projetos no GitHub. Os tokens ficam no backend: nada aqui os recebe. */
export const github = {
  state: () => invoke<GhState>('gh_state'),
  setClientId: (clientId: string) => invoke<void>('gh_set_client_id', { clientId }),
  startLogin: () => invoke<LoginCode>('gh_login_start'),
  finishLogin: () => invoke<GhAccount>('gh_login_finish'),
  cancelLogin: () => invoke<void>('gh_login_cancel'),
  updateAccount: (account: GhAccount) => invoke<void>('gh_update_account', { account }),
  removeAccount: (id: number) => invoke<boolean>('gh_remove_account', { id }),
  repos: (account: number, page: number) => invoke<RepoPage>('gh_repos', { account, page }),
  repo: (account: number, link: string) => invoke<Repo>('gh_repo', { account, link }),
  fork: (account: number, slug: string) => invoke<Repo>('gh_fork', { account, slug }),
  clone: (args: CloneRequest) => invoke<string>('gh_clone', { args }),
  cancelClone: (id: string) => invoke<void>('gh_cancel_clone', { id }),
  installGit: () => invoke<void>('install_git'),
}

/** Comandos que trabalham na pasta de um projeto. */
export const project = (workspaceId: string) => ({
  list: (path: string) => invoke<FileEntry[]>('list_dir', { workspaceId, path }),
  listAllFiles: () => invoke<string[]>('list_all_files', { workspaceId }),
  read: (path: string) => invoke<FileContent>('read_file', { workspaceId, path }),
  write: (path: string, text: string, expected: number | null) =>
    invoke<number>('write_file', { workspaceId, path, text, expected }),
  stat: (paths: string[]) => invoke<number[]>('stat_files', { workspaceId, paths }),
  create: (path: string, dir: boolean) => invoke<void>('create_entry', { workspaceId, path, dir }),
  rename: (from: string, to: string) => invoke<void>('rename_entry', { workspaceId, from, to }),
  recycle: (path: string) => invoke<void>('recycle_entry', { workspaceId, path }),
  search: (query: string, regex: boolean, matchCase: boolean) =>
    invoke<SearchHit[]>('search_files', { workspaceId, query, regex, case: matchCase }),
  git: {
    status: () => invoke<GitStatus>('git_status', { workspaceId }),
    init: () => invoke<void>('git_init', { workspaceId }),
    stage: (paths: string[]) => invoke<void>('git_stage', { workspaceId, paths }),
    unstage: (paths: string[]) => invoke<void>('git_unstage', { workspaceId, paths }),
    discard: (path: string, untracked: boolean) => invoke<void>('git_discard', { workspaceId, path, untracked }),
    commit: (message: string) => invoke<void>('git_commit', { workspaceId, message }),
    diff: (path: string, oldPath: string | null, staged: boolean) =>
      invoke<GitDiff>('git_diff', { workspaceId, path, oldPath, staged }),
    branches: () => invoke<GitBranches>('git_branches', { workspaceId }),
    switch: (branch: string, create: boolean) => invoke<void>('git_switch', { workspaceId, branch, create }),
  },
  versions: {
    save: (paths: string[], title: string, description: string) =>
      invoke<void>('save_version', { workspaceId, paths, title, description }),
    undo: () => invoke<Message>('undo_version', { workspaceId }),
    discard: (changes: ChangeRef[]) => invoke<void>('discard_changes', { workspaceId, changes }),
    backups: () => invoke<Backup[]>('discard_backups', { workspaceId }),
    restoreBackup: (id: string) => invoke<void>('restore_backup', { workspaceId, id }),
    keep: () => invoke<void>('keep_changes', { workspaceId }),
    kept: () => invoke<Kept[]>('kept_changes', { workspaceId }),
    restoreKept: (id: string) => invoke<void>('restore_kept', { workspaceId, id }),
    history: (skip: number) => invoke<Version[]>('version_history', { workspaceId, skip }),
    files: (id: string) => invoke<Change[]>('version_files', { workspaceId, id }),
    diff: (id: string, path: string, oldPath: string | null) => invoke<GitDiff>('version_diff', { workspaceId, id, path, oldPath }),
    changeDiff: (path: string, oldPath: string | null) => invoke<GitDiff>('change_diff', { workspaceId, path, oldPath }),
    goBack: (id: string) => invoke<void>('go_back', { workspaceId, id }),
  },
  lines: {
    list: () => invoke<Lines>('lines_list', { workspaceId }),
    change: (name: string, create: boolean, setAside: boolean) =>
      invoke<string>('change_line', { workspaceId, name, create, setAside }),
    remove: (name: string, force: boolean) => invoke<void>('delete_line', { workspaceId, name, force }),
    join: (name: string) => invoke<void>('join_line', { workspaceId, name }),
    conflicts: () => invoke<Conflicts>('conflict_list', { workspaceId }),
    conflictDiff: (path: string) => invoke<GitDiff>('conflict_diff', { workspaceId, path }),
    resolve: (path: string, how: 'mine' | 'other' | 'manual') => invoke<void>('resolve_conflict', { workspaceId, path, how }),
    conclude: () => invoke<void>('conclude_conflict', { workspaceId }),
    cancel: () => invoke<void>('cancel_join', { workspaceId }),
  },
  gh: {
    state: () => invoke<ProjectState>('project_state', { workspaceId }),
    setAccount: (account: number | null) => invoke<void>('project_account', { workspaceId, account }),
    fetch: () => invoke<void>('project_fetch', { workspaceId }),
    update: (rebase: boolean) => invoke<void>('project_update', { workspaceId, rebase }),
    send: () => invoke<void>('project_send', { workspaceId }),
    publish: (account: number, repo: NewRepo) => invoke<void>('project_publish', { workspaceId, account, repo }),
    pulls: () => invoke<PullsView>('project_pulls', { workspaceId }),
    createPull: (title: string, body: string, base: string) =>
      invoke<PullRequest>('project_create_pull', { workspaceId, title, body, base }),
  },
})
