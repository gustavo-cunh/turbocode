<script lang="ts">
  import { untrack } from 'svelte'
  import { open } from '@tauri-apps/plugin-dialog'
  import { api, github } from '../../stores/api'
  import { app } from '../../stores/app.svelte'
  import { gh, type Download } from '../../stores/github.svelte'
  import { ago, explain, plural, tip, w } from '../../stores/text.svelte'
  import type { Repo } from '../../stores/types'
  import { attempt, openMenu, toast } from '../../stores/ui.svelte'
  import Icon from '../../ui/Icon.svelte'
  import Avatar from './Avatar.svelte'

  let repos = $state<Repo[]>([])
  let page = $state(0)
  let hasNext = $state(false)
  let loading = $state(false)
  let problem = $state<ReturnType<typeof explain>>(null)
  let query = $state('')
  let owner = $state('')
  let visibility = $state<'' | 'private' | 'public'>('')
  let busy = $state('')
  let now = $state(Date.now())

  const account = $derived(gh.account)
  const firstUse = $derived(!gh.accounts.length || !gh.state?.dirChosen)
  const link = $derived(/github\.com[/:][^/\s]+\/[^/\s]+/.test(query))
  const owners = $derived([...new Set(repos.map((r) => r.owner))])
  const shown = $derived(repos.filter((r) =>
    (!owner || r.owner === owner) && (!visibility || r.private === (visibility === 'private')) &&
    (link || `${r.slug} ${r.description}`.toLowerCase().includes(query.trim().toLowerCase()))))

  /** Muda a cada troca de conta: respostas atrasadas da anterior são ignoradas. */
  let turn = 0
  async function load(next: number) {
    if (!account) return
    const mine = next === 1 ? ++turn : turn
    const id = account.id
    loading = true
    try {
      const r = await github.repos(id, next)
      if (mine !== turn) return
      repos = next === 1 ? r.repos : [...repos, ...r.repos]
      page = next
      hasNext = r.hasNext
      problem = null
      gh.owners[id] = [...new Set(repos.filter((x) => x.canPush).map((x) => x.owner))]
    } catch (err) {
      if (mine !== turn) return
      problem = explain(err)
      if (!problem) toast(String(err), true)
    } finally {
      if (mine === turn) loading = false
    }
  }
  const id = $derived(account?.id)
  $effect(() => {
    void id
    untrack(() => {
      repos = []
      owner = ''
      hasNext = false
      void load(1)
    })
  })
  // A busca vale para todos os projetos, então traz as páginas que faltam.
  $effect(() => {
    if (query.trim() && !link && hasNext && !loading && page < 20) void load(page + 1)
  })
  $effect(() => {
    if (!gh.downloads.some((d) => !d.path)) return
    const t = setInterval(() => (now = Date.now()), 1000)
    return () => clearInterval(t)
  })

  async function fixProblem() {
    if (!account) return
    const { id } = account
    await gh.run(() => github.repos(id, 1))
    await load(1)
  }
  async function chooseDir() {
    const path = await attempt(open({ directory: true, title: 'Pasta para guardar seus projetos' }))
    if (typeof path === 'string') await saveDir(path)
  }
  async function saveDir(path: string) {
    await attempt(api.setSetting('projects.dir', path))
    await gh.load()
  }
  async function fromLink() {
    if (!account) return void gh.login()
    const { id } = account
    busy = 'link'
    const r = await gh.run(() => github.repo(id, query))
    busy = ''
    if (r) await get(r)
  }
  async function get(r: Repo) {
    if (r.local) return void app.openPath(r.local)
    if (!gh.state?.gitInstalled && !(await gh.installGit())) return
    await gh.askDownload(r, account!.id)
  }
  async function fork(r: Repo) {
    const { id } = account!
    busy = r.slug
    toast('Criando a sua cópia no GitHub. Pode levar um minuto.')
    const copy = await gh.run(() => github.fork(id, r.slug))
    busy = ''
    if (copy) await gh.askDownload(copy, id, r.slug)
  }
  async function create() {
    const p = await app.addProject()
    if (!p) return
    await p.refreshGit()
    if (p.git?.hasRemote) return toast('Este projeto já está publicado.')
    await gh.publish(p)
  }
  async function openDownload(d: Download) {
    gh.dismiss(d.id)
    await app.openPath(d.path!)
  }
  function left(d: Download) {
    const spent = (now - d.startedAt) / 1000
    if (d.percent < 5 || spent < 4) return 'calculando o tempo'
    const s = (spent / d.percent) * (100 - d.percent)
    return s < 60 ? 'falta menos de um minuto' : `faltam cerca de ${plural(Math.ceil(s / 60), 'minuto', 'minutos')}`
  }
  function accounts(e: MouseEvent) {
    openMenu(e, [
      ...gh.accounts.map((a) => ({ label: a.nick, hint: a.login, checked: a.id === account?.id, run: () => gh.select(a.id) })),
      { separator: true },
      { label: 'Adicionar outra conta…', run: () => void gh.login() },
      { label: 'Gerenciar contas…', run: () => void gh.manage() },
    ])
  }
  function repoMenu(e: MouseEvent, r: Repo) {
    openMenu(e, [
      ...(r.local ? [{ label: 'Baixar de novo em outra pasta…', run: () => void gh.askDownload(r, account!.id) }] : []),
      { label: `${w('fork')}…`, hint: tip('fork'), run: () => void fork(r) },
    ])
  }
</script>

<main class="scroll">
  <div class="page">
    {#if gh.state && !gh.state.gitInstalled}
      <div class="warn"><span class="grow">Falta instalar o Git, o programa gratuito que guarda as versões dos projetos.</span>
        <button class="btn primary" onclick={() => gh.installGit()}>Instalar o Git</button></div>
    {/if}

    {#if firstUse}
      <div class="kicker">CONTROLE INICIAL</div>
      <h1>Vamos começar</h1>
      <p class="muted lead">Três passos e seu projeto está aberto aqui.</p>
      <ol class="steps">
        <li class="mgk-card mgk-ticks" class:done={gh.accounts.length} class:now={!gh.accounts.length}>
          <span class="mgk-tick-tr" aria-hidden="true"></span>
          <span class="mgk-tick-bl" aria-hidden="true"></span>
          <div class="grow"><h2>Conectar sua conta do GitHub</h2>
            <p class="muted">{account ? `Conectado como ${account.login}.` : 'O GitHub guarda seus projetos na internet, com todas as versões.'}</p></div>
          {#if !gh.accounts.length}<button class="btn primary" onclick={() => gh.login()}>Entrar com o GitHub</button>{/if}
        </li>
        <li class="mgk-card mgk-ticks" class:now={gh.accounts.length}>
          <span class="mgk-tick-tr" aria-hidden="true"></span>
          <span class="mgk-tick-bl" aria-hidden="true"></span>
          <div class="grow"><h2>Escolher onde guardar os projetos</h2><p class="muted">Sugestão: {gh.state?.projectsDir}</p></div>
          {#if gh.accounts.length}
            <button class="btn" onclick={chooseDir}>Outra pasta…</button>
            <button class="btn primary" onclick={() => saveDir(gh.state!.projectsDir)}>Usar esta</button>
          {/if}
        </li>
        <li class="mgk-card">
          <div class="grow"><h2>Baixar o primeiro projeto</h2><p class="muted">Ou criar um novo a partir de uma pasta sua.</p></div>
        </li>
      </ol>
      <p class="muted or">Não quer usar o GitHub agora? <button class="link" onclick={() => app.addProject()}>Abrir uma pasta do computador</button></p>
    {:else if account}
      <div class="kicker">REPOSITÓRIOS & WORKSPACES</div>
      <div class="head">
        <h1 class="grow">Meus projetos</h1>
        <button class="btn who" aria-label="Conta: {account.nick}" onclick={accounts}><Avatar a={account} /><span class="ell">{account.nick}</span><Icon name="down" size={12} /></button>
      </div>
      <div class="row actions">
        <button class="btn" onclick={() => app.addProject()}><Icon name="folder" size={14} /> Abrir pasta do computador</button>
        <button class="btn" onclick={create}><Icon name="cloud" size={14} /> Criar projeto novo a partir de uma pasta</button>
      </div>
    {/if}

    {#each gh.downloads as d (d.id)}
      <div class="dl" role="status">
        <div class="grow">
          {#if d.path}<b>Projeto baixado</b><br /><span class="muted ell">{d.path}</span>
          {:else}<b>Baixando {d.slug}</b> <span class="muted tnum">{d.percent}%, {left(d)}</span><progress max="100" value={d.percent}></progress>{/if}
        </div>
        {#if d.path}
          <button class="btn" onclick={() => gh.dismiss(d.id)}>Agora não</button>
          <button class="btn primary" onclick={() => openDownload(d)}>Abrir nesta aba</button>
        {:else}<button class="btn" onclick={() => github.cancelClone(d.id)}>Cancelar</button>{/if}
      </div>
    {/each}

    {#if !firstUse && account}
      <div class="row filters">
        <input class="field grow" bind:value={query} placeholder="Buscar, ou colar o link de um projeto do GitHub" aria-label="Buscar projetos"
          onkeydown={(e) => { if (e.key === 'Enter' && link) void fromLink() }} />
        {#if !link && owners.length > 1}
          <select class="field" bind:value={owner} aria-label="De quem"><option value="">De todos</option>{#each owners as o}<option>{o}</option>{/each}</select>
        {/if}
        {#if !link}
          <select class="field" bind:value={visibility} aria-label="Visibilidade"><option value="">Públicos e privados</option><option value="private">Só privados</option><option value="public">Só públicos</option></select>
        {:else}<button class="btn primary" disabled={busy === 'link'} onclick={fromLink}>{busy === 'link' ? 'Procurando…' : 'Usar este link'}</button>{/if}
      </div>
      {#if problem}
        <div class="warn"><span class="grow"><b>{problem.title}.</b> {problem.text}</span><button class="btn primary" onclick={fixProblem}>{problem.label ?? 'Tentar de novo'}</button></div>
      {/if}
      <div class="list mgk-card mgk-ticks">
        <span class="mgk-tick-tr" aria-hidden="true"></span>
        <span class="mgk-tick-bl" aria-hidden="true"></span>
        {#each shown as r (r.slug)}
          <div class="repo" role="presentation" oncontextmenu={(e) => repoMenu(e, r)}>
            <div class="grow">
              <div class="row"><b class="ell">{r.owner === account.login ? r.name : r.slug}</b>
                {#if r.private}<span class="muted" title="Privado: só quem tem acesso vê"><Icon name="lock" size={13} /></span>{/if}
                {#if r.fork}<span class="muted small" title={tip('fork')}>cópia</span>{/if}</div>
              <div class="muted ell small">{r.pushedAt ? `Mudou ${ago(Date.parse(r.pushedAt))}` : ''}{r.description ? `. ${r.description}` : ''}</div>
            </div>
            {#if !r.canPush && !r.local}<button class="btn" disabled={!!busy} title="Você não pode enviar mudanças para este projeto; numa cópia sua, pode" onclick={() => fork(r)}>{busy === r.slug ? 'Copiando…' : w('fork')}</button>{/if}
            <button class="btn" class:primary={!!r.local} title={r.local ?? tip('clone')} onclick={() => get(r)}>{r.local ? 'Abrir' : 'Baixar'}</button>
          </div>
        {:else}
          {#if loading}<p class="empty">Carregando seus projetos…</p>
          {:else if !problem}<p class="empty">{repos.length ? 'Nenhum projeto com esse filtro.' : 'Esta conta ainda não tem projetos. Crie um a partir de uma pasta, ou cole o link de um.'}</p>{/if}
        {/each}
      </div>
      {#if hasNext}<button class="btn more" disabled={loading} onclick={() => load(page + 1)}>{loading ? 'Carregando…' : 'Mostrar mais'}</button>{/if}
    {/if}
  </div>
</main>

<style>
  main { background: transparent; }
  .page { width: min(780px, 100%); margin: 0 auto; padding: 36px 24px 48px; }
  h1 { font-size: 22px; font-weight: 600; letter-spacing: -0.025em; margin: 4px 0 0; }
  .lead { margin-top: 4px; }
  .steps { list-style: none; counter-reset: s; margin: 24px 0 0; padding: 0; display: grid; gap: 10px; }
  .steps li { counter-increment: s; display: flex; align-items: center; gap: 12px; padding: 14px 16px; opacity: 0.6; }
  .steps li::before {
    content: counter(s); width: 26px; height: 26px; flex: none; display: grid; place-items: center;
    border-radius: 50%; background: var(--surface-2); border: 1px solid var(--border-strong);
    font-family: var(--font-mono); font-size: 12px; font-weight: 600; color: var(--text-2);
  }
  .steps li.now { opacity: 1; background: var(--surface-1); border-color: color-mix(in srgb, var(--blood-500) 55%, transparent); }
  .steps li.now::before { border-color: var(--blood-500); background: var(--blood-900); color: var(--blood-400); }
  .steps li.done { opacity: 1; }
  .steps li.done::before { content: '✓'; background: var(--ok); border-color: var(--ok); color: #ffffff; }
  h2 { font-size: 14px; font-weight: 600; letter-spacing: -0.01em; }
  .or { margin-top: 20px; }
  .link { color: var(--blood-400); text-decoration: underline; text-underline-offset: 2px; }
  .head { display: flex; align-items: center; gap: 12px; }
  .who { display: flex; align-items: center; gap: 8px; max-width: 240px; }
  .actions { margin: 14px 0 20px; flex-wrap: wrap; }
  .actions .btn { display: inline-flex; align-items: center; gap: 7px; }
  .filters { gap: 8px; }
  .filters select { width: auto; }
  .list { margin-top: 12px; padding: 4px 12px; }
  .repo { display: flex; align-items: center; gap: 8px; padding: 10px 4px; border-bottom: 1px solid var(--border); min-width: 0; }
  .repo:last-child { border-bottom: 0; }
  .small { font-size: 12px; }
  .more { margin-top: 14px; }
  .warn, .dl { display: flex; align-items: center; gap: 10px; padding: 12px 14px; margin: 12px 0; border-radius: var(--radius-card); }
  .warn { background: var(--warn-bg); border: 1px solid var(--warn-border); color: var(--warn); }
  .dl { background: var(--surface-1); border: 1px solid var(--border); }
  .dl .ell { display: block; }
  progress { display: block; width: 100%; height: 6px; margin-top: 8px; accent-color: var(--blood-500); }
</style>
