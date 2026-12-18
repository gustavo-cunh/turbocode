// Única porta de saída para o backend. Os nomes espelham os comandos em src-tauri/src/main.rs.
import { Channel, invoke } from '@tauri-apps/api/core'
import type {
  AgentCatalog, Answer, BusEntry, ChatState, Conversation, Detection, FileContent, FileEntry, GitBranches, GitDiff, GitStatus,
  HistoryMessage, NewSession, Profile, SearchHit, SessionInfo, ShellInfo, StartMode, Workspace,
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

  busLog: (workspaceId: string) => invoke<BusEntry[]>('bus_log', { workspaceId }),
  resolveConfirm: (messageId: number, allow: boolean) => invoke<void>('resolve_confirm', { messageId, allow }),

  history: (workspaceId: string, query: string, deep: boolean) =>
    invoke<[Conversation[], string[]]>('history', { workspaceId, query, deep }),
  conversation: (workspaceId: string, c: Conversation) =>
    invoke<HistoryMessage[]>('conversation', { workspaceId, agentId: c.agentId, profileId: c.profileId, id: c.id }),
}

/** Comandos que trabalham na pasta de um projeto. */
export const project = (workspaceId: string) => ({
  list: (path: string) => invoke<FileEntry[]>('list_dir', { workspaceId, path }),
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
    push: () => invoke<void>('git_push', { workspaceId }),
    pull: () => invoke<void>('git_pull', { workspaceId }),
  },
})
