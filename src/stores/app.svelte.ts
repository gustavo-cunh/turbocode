import { tick } from 'svelte'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow, UserAttentionType } from '@tauri-apps/api/window'
import { open } from '@tauri-apps/plugin-dialog'
import { api, project } from './api'
import { openChats } from './chat.svelte'
import { gh } from './github.svelte'
import type {
  AgentDef, BrowserState, BusEntry, Change, CliUpdate, Conversation, Detection, FileEntry, GitChange, GitDiff, HistoryMessage, Profile, ProjectState,
  SessionInfo, ShellInfo, StartMode, Status, UiEvent, Workspace,
} from './types'
import { ask, attempt, confirm, toast } from './ui.svelte'

export const TERMINAL = 'terminal'
export const SYSTEM_PROFILE: Omit<Profile, 'agentId'> = {
  id: 'default', name: 'Sistema', color: '#7d8791', dir: null,
}

export type View = 'agents' | 'files' | 'search' | 'git' | 'history' | 'prompts' | 'costs' | 'memory' | 'skills'
export type Pane = { kind: 'session'; id: string } | { kind: 'editor' } | { kind: 'preview'; url: string }
export type BottomTab = 'terminal' | 'bus' | 'processes' | 'commands'

/** Uma aba do editor: arquivo, comparação do git ou transcrição de conversa. */
export interface Doc {
  key: string
  kind: 'file' | 'diff' | 'chat' | 'conflicts'
  path: string
  text: string
  saved: string
  mtime: number
  /** O arquivo mudou no disco enquanto havia edição não salva. */
  conflict: boolean
  diff?: GitDiff
  /** Complemento do nome na aba. */
  note?: string
  chat?: { conversation: Conversation; messages: HistoryMessage[] }
  reveal?: { line: number; column: number }
}

interface Saved {
  view?: View
  panes?: Pane[]
  focused?: number
  files?: string[]
  active?: string | null
  expanded?: string[]
  bottom?: { open: boolean; tab: BottomTab; terminal: string | null }
  aiDock?: { open: boolean; sessionId: string | null; mode: 'session' | 'list' | 'orchestrator' }
}

/** Estado isolado de uma aba de projeto. Só é preenchido quando a aba é aberta pela primeira vez. */
export class Project {
  ws: Workspace
  fs: ReturnType<typeof project>
  loaded = $state(false)
  sessions = $state<SessionInfo[]>([])
  /** Muda a cada início, para o terminal se religar ao processo novo. */
  runs = $state<Record<string, number>>({})
  /** Tamanho do painel de cada sessão, para o processo já nascer com ele. */
  sizes: Record<string, { cols: number; rows: number }> = {}
  view = $state<View>('files')
  panes = $state<Pane[]>([])
  focused = $state(0)
  docs = $state<Doc[]>([])
  active = $state<string | null>(null)
  tree = $state<Record<string, FileEntry[]>>({})
  expanded = $state<string[]>([])
  bottom = $state<{ open: boolean; tab: BottomTab; terminal: string | null }>({
    open: false, tab: 'terminal', terminal: null,
  })
  aiDock = $state<{ open: boolean; sessionId: string | null; mode: 'session' | 'list' | 'orchestrator' }>({
    open: true, sessionId: null, mode: 'list',
  })
  bus = $state<BusEntry[]>([])
  /** O navegador embutido; nulo enquanto está fechado. */
  browser = $state<BrowserState | null>(null)
  /** Terminal que um agente abriu: aparece sem tirar o foco de onde o usuário digita. */
  quiet = $state('')
  /** O painel de comandos dos agentes já se abriu sozinho uma vez. */
  commandsShown = false
  commitMessage = $state('')
  git = $state<ProjectState | null>(null)
  gitError = $state('')
  /** Rascunho da próxima versão. */
  draft = $state({ title: '', description: '' })
  /** Caminhos desmarcados; o que não está aqui entra na versão. */
  skipped = $state<string[]>([])
  gitTab = $state<'changes' | 'history' | 'review'>('changes')
  /** Nome da operação em andamento, para os botões. */
  busy = $state('')

  constructor(ws: Workspace) {
    this.ws = ws
    this.fs = project(ws.id)
  }

  get doc() {
    return this.docs.find((d) => d.key === this.active)
  }
  get agentSessions() {
    return this.sessions.filter((s) => s.agentId !== TERMINAL)
  }
  get terminals() {
    return this.sessions.filter((s) => s.agentId === TERMINAL)
  }
  get dirty() {
    return this.docs.filter((d) => d.kind === 'file' && d.text !== d.saved)
  }
  running(s: SessionInfo) {
    return s.status !== 'exited' && s.status !== 'error'
  }
  session(id: string) {
    return this.sessions.find((s) => s.id === id)
  }

  async load() {
    if (this.loaded) return
    let saved: Saved = {}
    try {
      saved = JSON.parse(this.ws.uiState)
    } catch {
      /* estado antigo ou corrompido: começa limpo */
    }
    this.sessions = (await attempt(api.sessions(this.ws.id))) ?? []
    this.bus = (await attempt(api.busLog(this.ws.id))) ?? []
    this.browser = (await attempt(api.browser.state(this.ws.id))) ?? null
    this.view = saved.view && saved.view !== 'agents' ? saved.view : 'files'
    if (saved.bottom) this.bottom = saved.bottom
    if (saved.aiDock) {
      const valid = saved.aiDock.sessionId && this.session(saved.aiDock.sessionId) ? saved.aiDock.sessionId : (this.agentSessions.at(-1)?.id ?? null)
      this.aiDock = { open: saved.aiDock.open, sessionId: valid, mode: valid ? saved.aiDock.mode : 'list' }
    } else if (this.agentSessions.length) {
      this.aiDock = { open: true, sessionId: this.agentSessions.at(-1)!.id, mode: 'session' }
    }
    this.expanded = saved.expanded ?? []
    for (const path of saved.files ?? []) await this.loadFile(path).catch(() => {})
    this.active = this.docs.some((d) => d.key === saved.active) ? saved.active! : (this.docs[0]?.key ?? null)
    this.panes = (saved.panes ?? []).filter((p) => (p.kind === 'editor' ? this.docs.length > 0 : p.kind === 'preview' ? true : !!this.session(p.id)))
    this.focused = Math.min(saved.focused ?? 0, Math.max(0, this.panes.length - 1))
    this.loaded = true
    await this.listDir('')
    for (const dir of this.expanded) await this.listDir(dir)
  }

  snapshot(): string {
    const saved: Saved = {
      view: this.view,
      panes: this.panes,
      focused: this.focused,
      files: this.docs.filter((d) => d.kind === 'file').map((d) => d.path),
      active: this.doc?.kind === 'file' ? this.active : null,
      expanded: this.expanded,
      bottom: this.bottom,
      aiDock: this.aiDock,
    }
    return JSON.stringify(saved)
  }

  // --- versões e GitHub ---

  private reading = false
  async refreshGit() {
    if (this.reading) return
    this.reading = true
    try {
      const g = await this.fs.gh.state()
      // Só troca se mudou: evita redesenhar a lista a cada consulta.
      if (JSON.stringify(g) !== JSON.stringify(this.git)) this.git = g
      this.gitError = ''
      if (this.skipped.length) this.skipped = this.skipped.filter((s) => g.changes.some((c) => c.path === s))
    } catch (err) {
      this.git = null
      this.gitError = String(err)
    } finally {
      this.reading = false
    }
  }

  /** Executa uma operação de versões: marca como ocupado, explica falhas e atualiza a situação. */
  async act<T>(name: string, job: () => Promise<T>, done = ''): Promise<T | undefined> {
    if (this.busy) return
    this.busy = name
    let ok = false
    const r = await gh.run(async () => {
      const v = await job()
      ok = true
      return v
    }, this)
    this.busy = ''
    await this.refreshGit()
    void this.syncDisk()
    void this.refreshTree()
    if (ok && done) toast(done)
    return r
  }

  private putDiff(key: string, path: string, note: string, diff: GitDiff) {
    const doc: Doc = { key, kind: 'diff', path, text: '', saved: '', mtime: 0, conflict: false, diff, note }
    const i = this.docs.findIndex((d) => d.key === key)
    if (i >= 0) this.docs[i] = doc
    else this.docs.push(doc)
    this.active = key
    this.showEditor()
  }
  async openChange(c: Change) {
    if (c.kind === 'conflict') return this.openConflicts()
    const diff = await gh.run(() => this.fs.versions.changeDiff(c.path, c.oldPath), this)
    if (diff) this.putDiff(`change:${c.path}`, c.path, '(alterações)', diff)
  }
  async openVersionFile(id: string, title: string, c: Change) {
    const diff = await gh.run(() => this.fs.versions.diff(id, c.path, c.oldPath), this)
    if (diff) this.putDiff(`version:${id}:${c.path}`, c.path, `(${title.slice(0, 24)})`, diff)
  }
  async openConflicts() {
    if (!this.docs.some((d) => d.key === 'conflicts')) {
      this.docs.push({ key: 'conflicts', kind: 'conflicts', path: 'Mudanças que se chocam', text: '', saved: '', mtime: 0, conflict: false })
    }
    this.active = 'conflicts'
    this.showEditor()
  }

  // --- painéis ---

  show(pane: Pane, beside = false) {
    const same = this.panes.findIndex((p) =>
      p.kind === 'editor'
        ? pane.kind === 'editor'
        : p.kind === 'preview'
          ? pane.kind === 'preview'
          : pane.kind === 'session' && p.id === pane.id,
    )
    if (same >= 0) {
      if (pane.kind === 'preview') this.panes[same] = pane
      this.focused = same
    } else if (beside || this.panes.length === 0) {
      this.panes.push(pane)
      this.focused = this.panes.length - 1
    } else {
      this.panes[this.focused] = pane
    }
  }
  openAgent(id: string) {
    this.aiDock = { open: true, sessionId: id, mode: 'session' }
  }
  /** Mostra o navegador; com endereço, também vai até ele. */
  openPreview(url = '') {
    const before = this.panes.find((p) => p.kind === 'preview')
    this.show({ kind: 'preview', url: url || (before?.url ?? '') }, this.panes.length > 0)
    if (url) void attempt(api.browser.open(this.ws.id, url))
  }
  onBrowser(state: BrowserState) {
    this.browser = state
    const pane = this.panes.find((p) => p.kind === 'preview')
    if (pane && state.url.startsWith('http')) pane.url = state.url
  }
  /** Um agente rodou um comando num terminal visível. */
  showTerminal(id: string) {
    this.runs[id] = (this.runs[id] ?? 0) + 1
    this.quiet = id
    this.bottom = { open: true, tab: 'terminal', terminal: id }
  }
  /** Na primeira vez que um agente roda algo por conta própria, mostra onde acompanhar. */
  showCommands() {
    if (this.commandsShown) return
    this.commandsShown = true
    if (!this.bottom.open) this.bottom = { ...this.bottom, open: true, tab: 'commands' }
  }
  async sendPromptToActive(text: string): Promise<boolean> {
    const dockSession = this.aiDock.open && this.aiDock.sessionId ? this.session(this.aiDock.sessionId) : undefined
    const focusedPane = this.panes[this.focused]
    const target =
      (dockSession && this.running(dockSession) ? dockSession : undefined) ??
      (focusedPane?.kind === 'session' ? this.session(focusedPane.id) : undefined) ??
      this.agentSessions.find((s) => this.running(s))
    if (!target || !this.running(target)) return false
    if (target.chat) {
      await attempt(api.chat.prompt(target.id, text))
    } else {
      await attempt(api.sessionTask(target.id, text))
    }
    return true
  }
  closePane(i: number) {
    if (this.panes[i]?.kind === 'preview') {
      this.browser = null
      void api.browser.close(this.ws.id).catch(() => {})
    }
    this.panes.splice(i, 1)
    if (this.focused >= i) this.focused = Math.max(0, this.focused - 1)
  }

  // --- sessões ---

  async create(
    agentId: string,
    opts: { profileId?: string; shell?: string; nativeId?: string; title?: string; mode?: StartMode; beside?: boolean; chat?: boolean } = {},
  ) {
    const { mode = 'new', beside = false, ...rest } = opts
    // O login é sempre na tela da própria CLI.
    if (mode === 'login') rest.chat = false
    const s = await attempt(api.createSession({ workspaceId: this.ws.id, agentId, ...rest }))
    if (!s) return
    this.sessions.push(s)
    if (agentId === TERMINAL) {
      this.bottom = { open: true, tab: 'terminal', terminal: s.id }
    } else if (beside) {
      this.show({ kind: 'session', id: s.id }, true)
    } else {
      this.openAgent(s.id)
    }
    await this.start(s.id, mode)
    return s
  }

  async start(id: string, mode: StartMode) {
    if (this.session(id)?.chat && !(await this.trusted())) return
    await tick()
    const { cols, rows } = this.sizes[id] ?? { cols: 120, rows: 30 }
    await attempt(api.startSession(id, mode, cols, rows))
    this.runs[id] = (this.runs[id] ?? 0) + 1
  }

  /** No terminal a CLI pergunta isto sozinha; no modo chat ela supõe que sim, então o app pergunta. */
  private async trusted() {
    const key = `trust:${this.ws.path.toLowerCase()}`
    if ((await attempt(api.setting(key))) === '1') return true
    const ok = await confirm(
      `Você confia em ${this.ws.name}?`,
      `Os agentes vão ler, editar e executar arquivos em ${this.ws.path}, e aplicar as configurações e automações que a pasta trouxer. Se ela veio de outra pessoa, confira antes.`,
      'Confio nesta pasta',
    )
    if (ok) await attempt(api.setSetting(key, '1'))
    return ok
  }

  /** Troca entre chat e terminal. O processo reinicia, mas a conversa é a mesma. */
  async setChat(s: SessionInfo, chat: boolean) {
    if (s.status === 'working' || s.status === 'awaiting') {
      const ok = await confirm(
        `Trocar "${s.title}" agora?`,
        'O agente está no meio de uma tarefa, que será interrompida. A conversa continua no outro modo.',
        'Interromper e trocar',
        true,
      )
      if (!ok) return
    }
    const info = await attempt(api.setChat(s.id, chat))
    if (!info) return
    this.sessions[this.sessions.findIndex((x) => x.id === s.id)] = info
    await this.start(s.id, 'resume')
  }

  async restartWith(id: string, profileId: string) {
    const info = await attempt(api.switchSessionProfile(id, profileId))
    if (!info) return
    const i = this.sessions.findIndex((s) => s.id === id)
    this.sessions[i] = info
    await this.start(id, 'new')
  }

  async remove(id: string) {
    const s = this.session(id)
    if (!s) return
    if (s.agentId !== TERMINAL && this.running(s)) {
      const ok = await confirm(
        `Encerrar "${s.title}"?`,
        'O agente e tudo o que ele iniciou serão encerrados. A conversa continua no histórico, se a CLI a tiver salvo.',
        'Encerrar sessão',
        true,
      )
      if (!ok) return
    }
    if ((await attempt(api.removeSession(id).then(() => true))) !== true) return
    this.sessions = this.sessions.filter((x) => x.id !== id)
    const pane = this.panes.findIndex((p) => p.kind === 'session' && p.id === id)
    if (pane >= 0) this.closePane(pane)
    if (this.aiDock.sessionId === id) {
      const next = this.agentSessions.at(-1)?.id ?? null
      this.aiDock.sessionId = next
      if (!next) this.aiDock.mode = 'list'
    }
    if (this.bottom.terminal === id) {
      this.bottom.terminal = this.terminals.at(-1)?.id ?? null
      if (!this.bottom.terminal) this.bottom.open = false
    }
  }

  async toggleTerminal() {
    if (this.bottom.open && this.bottom.tab === 'terminal') {
      this.bottom.open = false
    } else if (this.terminals.length === 0) {
      await this.create(TERMINAL)
    } else {
      const current = this.terminals.find((t) => t.id === this.bottom.terminal) ?? this.terminals[0]
      this.bottom = { open: true, tab: 'terminal', terminal: current.id }
    }
  }

  // --- arquivos ---

  async listDir(path: string) {
    try {
      this.tree[path] = await this.fs.list(path)
    } catch {
      delete this.tree[path]
      this.expanded = this.expanded.filter((p) => p !== path)
    }
  }
  async refreshTree() {
    await Promise.all(['', ...this.expanded].map((p) => this.listDir(p)))
  }

  private async loadFile(path: string) {
    const f = await this.fs.read(path)
    this.docs.push({ key: path, kind: 'file', path, text: f.text, saved: f.text, mtime: f.mtime, conflict: false })
  }

  async openFile(path: string, reveal?: { line: number; column: number }) {
    if (!this.docs.some((d) => d.key === path)) {
      if ((await attempt(this.loadFile(path).then(() => true))) !== true) return
    }
    this.active = path
    this.doc!.reveal = reveal
    this.showEditor()
  }

  private showEditor() {
    // Não toma o lugar de um agente: abre ao lado.
    this.show({ kind: 'editor' }, this.panes[this.focused]?.kind === 'session')
  }

  async openDiff(change: GitChange, staged: boolean) {
    const diff = await attempt(this.fs.git.diff(change.path, change.oldPath, staged))
    if (!diff) return
    this.putDiff(`diff:${staged}:${change.path}`, change.path, staged ? '(preparado)' : '(alterações)', diff)
  }

  async openChat(c: Conversation) {
    const key = `chat:${c.agentId}:${c.id}`
    if (!this.docs.some((d) => d.key === key)) {
      const messages = await attempt(api.conversation(this.ws.id, c))
      if (!messages) return
      this.docs.push({
        key, kind: 'chat', path: c.title, text: '', saved: '', mtime: 0, conflict: false,
        chat: { conversation: c, messages },
      })
    }
    this.active = key
    this.showEditor()
  }

  async save(doc: Doc) {
    if (doc.kind !== 'file') return
    const text = doc.text
    try {
      doc.mtime = await this.fs.write(doc.path, text, doc.mtime)
    } catch (err) {
      if (String(err) !== 'CONFLITO') return toast(String(err), true)
      const r = await ask({
        title: `${doc.path} mudou no disco`,
        text: 'Outro programa, talvez um agente, alterou este arquivo depois que você o abriu.',
        choices: [
          { label: 'Carregar do disco', value: 'load' },
          { label: 'Sobrescrever com a minha versão', value: 'force', kind: 'danger' },
        ],
      })
      if (r === 'load') return this.reload(doc)
      if (r !== 'force') return
      const m = await attempt(this.fs.write(doc.path, text, null))
      if (m === undefined) return
      doc.mtime = m
    }
    doc.saved = text
    doc.conflict = false
  }

  private async reload(doc: Doc) {
    const f = await attempt(this.fs.read(doc.path))
    if (!f) return
    Object.assign(doc, { text: f.text, saved: f.text, mtime: f.mtime, conflict: false })
  }

  /** Acompanha o que os agentes escrevem: recarrega arquivos limpos e marca conflito nos editados. */
  async syncDisk() {
    const files = this.docs.filter((d) => d.kind === 'file')
    if (!files.length) return
    const times = await this.fs.stat(files.map((d) => d.path)).catch(() => null)
    if (!times) return
    for (const [i, doc] of files.entries()) {
      if (times[i] === doc.mtime || times[i] === 0) continue
      if (doc.text === doc.saved) await this.reload(doc)
      else doc.conflict = true
    }
  }

  async closeDoc(key: string) {
    const doc = this.docs.find((d) => d.key === key)
    if (!doc) return
    if (doc.kind === 'file' && doc.text !== doc.saved) {
      const r = await ask({
        title: `Salvar ${doc.path}?`,
        text: 'As alterações serão perdidas se você não salvar.',
        choices: [
          { label: 'Não salvar', value: 'drop', kind: 'danger' },
          { label: 'Salvar', value: 'save', kind: 'primary' },
        ],
      })
      if (!r) return
      if (r === 'save') {
        await this.save(doc)
        if (doc.text !== doc.saved) return
      }
    }
    const i = this.docs.findIndex((d) => d.key === key)
    this.docs.splice(i, 1)
    if (this.active === key) this.active = this.docs[Math.min(i, this.docs.length - 1)]?.key ?? null
    if (this.docs.length === 0) {
      const pane = this.panes.findIndex((p) => p.kind === 'editor')
      if (pane >= 0) this.closePane(pane)
    }
  }
}

class App {
  ready = $state(false)
  /** Aba inicial ("Nova aba"), aberta no lugar de um projeto. */
  home = $state(false)
  projects = $state<Project[]>([])
  activeId = $state<string | null>(null)
  agents = $state<AgentDef[]>([])
  detected = $state<Record<string, Detection>>({})
  detecting = $state(true)
  shells = $state<ShellInfo[]>([])
  profiles = $state<Profile[]>([])
  /** Conta em vigor por agente (padrão) e por "agente:projeto". */
  active = $state<Record<string, string>>({})
  /** Atualizações de CLIs e do próprio app. */
  appVersion = $state('0.1.0')
  cliUpdates = $state<CliUpdate[]>([])
  checkingUpdates = $state(false)
  appUpdateAvailable = $state<string | null>(null)
  updatesDialog = $state(false)
  settingsDialog = $state(false)
  remoteDialog = $state(false)
  remoteRunning = $state(false)
  palette = $state<null | 'files' | 'commands'>(null)

  get updateCount() {
    return this.cliUpdates.filter((u) => u.hasUpdate).length + (this.appUpdateAvailable ? 1 : 0)
  }

  get current() {
    return this.home ? undefined : this.projects.find((p) => p.ws.id === this.activeId)
  }
  agent(id: string) {
    return this.agents.find((a) => a.id === id)
  }
  profile(id: string | null): Omit<Profile, 'agentId'> {
    return this.profiles.find((p) => p.id === id) ?? SYSTEM_PROFILE
  }
  profilesOf(agentId: string) {
    return [SYSTEM_PROFILE, ...this.profiles.filter((p) => p.agentId === agentId)]
  }
  multiAccount(a: AgentDef) {
    return Object.keys(a.profile.env).length > 0
  }
  activeProfile(agentId: string, ws: string) {
    return this.active[`${agentId}:${ws}`] ?? this.active[agentId] ?? SYSTEM_PROFILE.id
  }

  async init() {
    await listen<UiEvent>('core', (e) => this.onEvent(e.payload))
    const [list, catalog, profiles, last] = await Promise.all([
      api.workspaces(), api.agentCatalog(), api.profiles(), api.setting('activeWorkspace'),
    ])
    this.agents = catalog.agents
    for (const err of catalog.errors) toast(`Arquivo de agente ignorado. ${err}`, true)
    this.profiles = profiles
    this.projects = list.map((w) => new Project(w))
    // Se a interface recarregou, uma página pode ter ficado onde estava; o painel a põe no lugar de novo.
    for (const w of list) await api.browser.place(w.id, null, 1).catch(() => {})
    await Promise.all([this.loadActive(), gh.load()])
    this.ready = true
    if (list.length) await this.activate(list.some((w) => w.id === last) ? last! : list[0].id)
    else this.home = true
    void this.detect()
    void api.appVersion().then((v) => (this.appVersion = v)).catch(() => {})
    void this.checkUpdates(true)
  }

  async checkUpdates(silent = false) {
    if (this.checkingUpdates) return
    this.checkingUpdates = true
    try {
      const cli = await api.checkCliUpdates().catch(() => [] as CliUpdate[])
      this.cliUpdates = cli
      try {
        const { check } = await import('@tauri-apps/plugin-updater')
        const upd = await check()
        this.appUpdateAvailable = upd?.version ?? null
      } catch {
        // Updater ainda sem endpoint/pubkey configurado ou sem rede
      }
      if (!silent && this.updateCount === 0) toast('Tudo atualizado.')
    } finally {
      this.checkingUpdates = false
    }
  }

  async detect() {
    this.detecting = true
    const [found, shells] = await Promise.all([attempt(api.detectAgents()), attempt(api.shells())])
    this.detected = Object.fromEntries((found ?? []).map((d) => [d.agentId, d]))
    this.shells = shells ?? []
    this.detecting = false
  }

  async loadActive() {
    const keys = this.agents.flatMap((a) => [a.id, ...this.projects.map((p) => `${a.id}:${p.ws.id}`)])
    const values = await Promise.all(keys.map((k) => api.setting(`profile:${k}`)))
    this.active = Object.fromEntries(keys.flatMap((k, i) => (values[i] ? [[k, values[i]!]] : [])))
  }

  private onEvent(e: UiEvent) {
    if (e.type === 'status') {
      for (const p of this.projects) {
        const s = p.session(e.id)
        if (!s) continue
        s.status = e.status
        if (e.status === 'awaiting' && !document.hasFocus()) {
          void getCurrentWindow().requestUserAttention(UserAttentionType.Informational)
        }
      }
    } else if (e.type === 'chat') {
      openChats.get(e.id)?.push(e.rev, e.patch)
      if (e.patch.op === 'item' && e.patch.item.tool?.kind === 'execute' && e.patch.item.tool.status === 'running') {
        this.projects.find((p) => p.session(e.id))?.showCommands()
      }
    } else if (e.type === 'browser') {
      this.projects.find((p) => p.ws.id === e.workspaceId)?.onBrowser(e.state)
    } else if (e.type === 'clone') {
      gh.progress(e.id, e.percent)
    } else if (e.type === 'busLog') {
      this.projects.find((p) => p.ws.id === e.entry.workspaceId)?.bus.push(e.entry)
    } else if (e.type === 'sessionCreated') {
      const p = this.projects.find((x) => x.ws.id === e.session.workspaceId)
      if (p && !p.sessions.some((s) => s.id === e.session.id)) {
        p.sessions.push(e.session)
        // Terminal aberto por um agente: a ação "terminal", logo em seguida, o mostra.
        if (e.session.agentId === TERMINAL) return
        if (e.openInGrid) {
          p.show({ kind: 'session', id: e.session.id }, true)
        } else {
          p.aiDock.open = true
          if (!p.aiDock.sessionId) {
            p.aiDock.sessionId = e.session.id
            p.aiDock.mode = 'session'
          }
        }
        toast(`O agente "${e.session.title}" foi aberto.`)
      }
    } else if (e.type === 'uiAction') {
      const p = this.projects.find((x) => x.ws.id === e.workspaceId) ?? this.current
      if (e.action === 'focusWorkspace' && e.payload) {
        void this.activate(e.payload)
      } else if (e.action === 'openPreview' && p) {
        p.openPreview(e.payload)
      } else if (e.action === 'terminal' && p) {
        p.showTerminal(e.payload)
      } else if (e.action === 'openFile' && p) {
        try {
          const parsed = JSON.parse(e.payload) as { path: string; line?: number }
          if (parsed.path) void p.openFile(parsed.path, parsed.line ? { line: parsed.line, column: 1 } : undefined)
        } catch {
          if (e.payload) void p.openFile(e.payload)
        }
      } else if (e.action === 'notify' && e.payload) {
        toast(e.payload)
      }
    } else {
      void this.confirmBus(e.request)
    }
  }

  private async confirmBus(r: Extract<UiEvent, { type: 'busConfirm' }>['request']) {
    const name = this.projects.find((p) => p.ws.id === r.workspaceId)?.ws.name ?? ''
    if (!document.hasFocus()) void getCurrentWindow().requestUserAttention(UserAttentionType.Critical)
    const choice = await ask({
      title: r.action ? `${r.from} quer ${r.action}` : `${r.from} quer enviar isto a ${r.to}`,
      text: r.action
        ? `Projeto ${name}. Permita só se isso fizer parte do que você pediu.`
        : `Projeto ${name}. A mensagem pode levar a uma ação destrutiva.`,
      detail: r.text,
      choices: [
        { label: 'Recusar', value: 'no', kind: 'danger' },
        { label: r.action ? 'Permitir' : 'Permitir envio', value: 'yes', kind: 'primary' },
      ],
    })
    const answer = api.resolveConfirm(r.messageId, choice === 'yes')
    // Recusar um pedido que já expirou não muda nada: não há o que avisar.
    if (choice === 'yes') await attempt(answer)
    else await answer.catch(() => {})
  }

  // --- abas ---

  async activate(id: string) {
    this.home = false
    this.activeId = id
    void api.setSetting('activeWorkspace', id)
    await this.current?.load()
  }

  cycle(step: number) {
    const i = this.projects.findIndex((p) => p.ws.id === this.activeId)
    const next = this.projects[(i + step + this.projects.length) % this.projects.length]
    if (next) void this.activate(next.ws.id)
  }

  async addProject() {
    const path = await attempt(open({ directory: true, title: 'Abrir pasta de projeto' }))
    if (typeof path === 'string') return this.openPath(path)
  }

  async openPath(path: string) {
    const existing = this.projects.find((p) => p.ws.path.toLowerCase() === path.toLowerCase())
    if (existing) {
      await this.activate(existing.ws.id)
      return existing
    }
    const ws = await attempt(api.addWorkspace(path))
    if (!ws) return
    this.projects.push(new Project(ws))
    await this.activate(ws.id)
    return this.current
  }

  async closeProject(p: Project) {
    const agents = p.agentSessions.filter((s) => p.running(s)).length
    const dirty = p.dirty.length
    if (agents || dirty || p.sessions.length) {
      const parts = [
        agents && `${agents} ${agents === 1 ? 'agente em execução será encerrado' : 'agentes em execução serão encerrados'}`,
        dirty && `${dirty} ${dirty === 1 ? 'arquivo não salvo será perdido' : 'arquivos não salvos serão perdidos'}`,
      ].filter(Boolean)
      const text = `${parts.length ? parts.join(' e ') + '. ' : ''}A lista de sessões desta aba será apagada. Os arquivos da pasta e o histórico das CLIs não mudam.`
      if (!(await confirm(`Fechar a aba ${p.ws.name}?`, text[0].toUpperCase() + text.slice(1), 'Fechar aba', true))) return
    }
    if ((await attempt(api.removeWorkspace(p.ws.id).then(() => true))) !== true) return
    const i = this.projects.indexOf(p)
    this.projects.splice(i, 1)
    if (this.activeId === p.ws.id) {
      const next = this.projects[Math.min(i, this.projects.length - 1)]
      this.activeId = null
      if (next) await this.activate(next.ws.id)
      else this.home = true
    }
  }

  async reorder(from: number, to: number) {
    const [p] = this.projects.splice(from, 1)
    this.projects.splice(to, 0, p)
    await attempt(api.reorderWorkspaces(this.projects.map((x) => x.ws.id)))
  }

  // --- contas ---

  async chooseProfile(p: Project, agentId: string, profileId: string) {
    const key = `${agentId}:${p.ws.id}`
    const scoped = key in this.active
    await attempt(api.setActiveProfile(agentId, scoped ? p.ws.id : null, profileId))
    this.active[scoped ? key : agentId] = profileId

    const others = p.agentSessions.filter((s) => s.agentId === agentId && p.running(s) && s.profileId !== profileId)
    if (!others.length) return
    const name = this.profile(profileId).name
    const list = others.map((s) => `${s.title} (${this.profile(s.profileId).name})`).join(', ')
    const r = await ask({
      title: `Usar "${name}" também agora?`,
      text: `Em execução com outra conta: ${list}. Reiniciar começa uma conversa nova, porque a atual pertence à outra conta.`,
      choices: [
        { label: 'Só nas próximas', value: 'later' },
        { label: others.length === 1 ? 'Reiniciar sessão' : `Reiniciar as ${others.length}`, value: 'restart', kind: 'danger' },
        { label: 'Abrir nova ao lado', value: 'beside', kind: 'primary' },
      ],
    })
    if (r === 'beside') await p.create(agentId, { profileId, beside: true })
    if (r === 'restart') for (const s of others) await p.restartWith(s.id, profileId)
  }

  async toggleProjectProfile(p: Project, agentId: string) {
    const key = `${agentId}:${p.ws.id}`
    const value = key in this.active ? null : this.activeProfile(agentId, p.ws.id)
    await attempt(api.setActiveProfile(agentId, p.ws.id, value))
    if (value) this.active[key] = value
    else delete this.active[key]
  }
}

export const app = new App()
