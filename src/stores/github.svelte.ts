import { openUrl } from '@tauri-apps/plugin-opener'
import { api, github as remote } from './api'
import type { Project } from './app.svelte'
import { explain, mode, type Explained } from './text.svelte'
import type { GhAccount, GhState, Repo } from './types'
import { ask, attempt, toast } from './ui.svelte'

/** Janelas do módulo; uma por vez, desenhadas por features/github/Dialogs.svelte. */
export type Modal =
  | { kind: 'login'; setup: boolean; done: (a: GhAccount | null) => void }
  | { kind: 'accounts'; done: () => void }
  | { kind: 'account'; p: Project; done: (ok: boolean) => void }
  | { kind: 'publish'; p: Project; done: (ok: boolean) => void }
  | { kind: 'join'; p: Project; done: () => void }
  | { kind: 'download'; repo: Repo; account: number; parent: string | null; done: () => void }

export interface Download {
  id: string
  slug: string
  percent: number
  startedAt: number
  /** Pasta, quando terminou. */
  path: string | null
}

class GitHub {
  state = $state<GhState | null>(null)
  modal = $state<Modal | null>(null)
  downloads = $state<Download[]>([])
  /** Conta em uso na tela inicial. */
  selected = $state<number | null>(Number(localStorage.getItem('gh.account')) || null)
  /** Donos vistos na lista de projetos, para oferecer ao publicar. */
  owners = $state<Record<number, string[]>>({})

  get accounts() {
    return this.state?.accounts ?? []
  }
  get account() {
    return this.accounts.find((a) => a.id === this.selected) ?? this.accounts[0]
  }
  select(id: number) {
    this.selected = id
    localStorage.setItem('gh.account', String(id))
  }

  async load() {
    this.state = (await attempt(remote.state())) ?? this.state
    mode.advanced = (await attempt(api.setting('git.advanced'))) === '1'
  }
  async setAdvanced(on: boolean) {
    mode.advanced = on
    await attempt(api.setSetting('git.advanced', on ? '1' : null))
  }

  /** Abre uma janela e espera ela fechar. */
  private show<T>(make: (done: (r: T) => void) => Modal): Promise<T> {
    return new Promise((resolve) => {
      const before = this.modal
      this.modal = make((r) => {
        this.modal = before
        resolve(r)
      })
    })
  }
  login(setup = false) {
    return this.show<GhAccount | null>((done) => ({ kind: 'login', setup, done }))
  }
  manage() {
    return this.show<void>((done) => ({ kind: 'accounts', done }))
  }
  chooseAccount(p: Project) {
    return this.show<boolean>((done) => ({ kind: 'account', p, done }))
  }
  publish(p: Project) {
    return this.show<boolean>((done) => ({ kind: 'publish', p, done }))
  }
  join(p: Project) {
    return this.show<void>((done) => ({ kind: 'join', p, done }))
  }
  askDownload(repo: Repo, account: number, parent: string | null = null) {
    return this.show<void>((done) => ({ kind: 'download', repo, account, parent, done }))
  }

  /** Executa; se falhar, explica e oferece a solução. Depois dela, tenta de novo quando faz sentido. */
  async run<T>(job: () => Promise<T>, p?: Project): Promise<T | undefined> {
    for (;;) {
      try {
        return await job()
      } catch (err) {
        const e = explain(err)
        if (!e) {
          toast(String(err), true)
          return
        }
        if (e.code === 'CANCELLED' || !(await this.solve(e, p))) return
      }
    }
  }

  /** Devolve true se vale repetir o que falhou. */
  private async solve(e: Explained, p?: Project): Promise<boolean> {
    const fix = e.fix
    const usable = fix && (p || !['update', 'conflicts', 'account', 'identity', 'keep', 'publish'].includes(fix))
    const go = await ask({
      title: e.title,
      text: e.text,
      more: e.code === 'SSO' ? '' : e.detail,
      cancel: usable ? 'Agora não' : 'Entendi',
      choices: usable ? [{ label: e.label ?? 'Tentar de novo', value: 'go', kind: 'primary' }] : [],
    })
    if (go !== 'go') return false
    switch (fix) {
      case 'login':
        return (await this.login()) !== null
      case 'setup':
        return (await this.login(true)) !== null
      case 'install':
        return this.installGit()
      case 'sso': {
        // O endereço vem da resposta do GitHub; nada além dele é aberto.
        await openUrl(/^https:\/\/github\.com\//.test(e.detail) ? e.detail : 'https://github.com/settings/applications')
        return (await ask({ title: 'Já confirmou na página da organização?', choices: [{ label: 'Tentar de novo', value: 'go', kind: 'primary' }] })) === 'go'
      }
      case 'account':
      case 'identity':
        return this.chooseAccount(p!)
      case 'publish':
        await this.publish(p!)
        return false
      case 'conflicts':
        await p!.openConflicts()
        return false
      case 'update':
        return (await this.run(() => p!.fs.gh.update(false).then(() => true), p)) === true
      case 'keep':
        if ((await this.run(() => p!.fs.versions.keep().then(() => true), p)) !== true) return false
        toast('Alterações guardadas. Elas ficam em "Guardado para depois".')
        return true
      default:
        return true
    }
  }

  async installGit(): Promise<boolean> {
    toast('Instalando o Git. O Windows vai pedir sua permissão.')
    const ok = (await this.run(() => remote.installGit().then(() => true))) === true
    if (ok) {
      toast('Git instalado.')
      await this.load()
    }
    return ok
  }

  // --- baixar ---

  progress(id: string, percent: number) {
    const d = this.downloads.find((x) => x.id === id)
    if (d) d.percent = percent
  }

  async download(args: { repo: Repo; account: number; parent: string | null; dir: string; branch: string; shallow: boolean }) {
    const { repo, account, parent, dir, branch, shallow } = args
    const id = crypto.randomUUID()
    this.downloads.push({ id, slug: repo.slug, percent: 0, startedAt: Date.now(), path: null })
    const path = await this.run(() => {
      this.progress(id, 0)
      return remote.clone({ id, account, slug: repo.slug, dir, branch: branch || null, shallow, parent })
    })
    const d = this.downloads.find((x) => x.id === id)
    if (path && d) Object.assign(d, { path, percent: 100 })
    else this.dismiss(id)
    return path
  }
  dismiss(id: string) {
    this.downloads = this.downloads.filter((d) => d.id !== id)
  }
}

export const gh = new GitHub()
