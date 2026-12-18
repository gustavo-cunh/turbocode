<script lang="ts">
  import type { Project } from '../stores/app.svelte'
  import type { GitChange, GitStatus } from '../stores/types'
  import { attempt, confirm, openMenu, prompt, toast, ui, type MenuItem } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'

  let { p }: { p: Project } = $props()
  let st = $state<GitStatus | null>(null)
  let error = $state('')
  let busy = $state('')

  async function refresh() {
    try {
      st = await p.fs.git.status()
      error = ''
    } catch (e) {
      error = String(e)
    }
  }
  $effect(() => {
    void refresh()
    const t = setInterval(() => void (busy || refresh()), 3000)
    return () => clearInterval(t)
  })

  async function run(label: string, job: Promise<void>, done = '') {
    busy = label
    const ok = (await attempt(job.then(() => true))) === true
    busy = ''
    if (ok && done) toast(done)
    await refresh()
    return ok
  }
  const paths = (l: GitChange[]) => l.flatMap((c) => (c.oldPath ? [c.path, c.oldPath] : [c.path]))

  async function commit() {
    if (!st?.staged.length) {
      if (!st?.unstaged.length) return
      const ok = await confirm('Nada preparado', 'Preparar todas as alterações e fazer o commit?', 'Preparar tudo e commitar')
      if (!ok || !(await run('stage', p.fs.git.stage(paths(st.unstaged))))) return
    }
    if (await run('commit', p.fs.git.commit(p.commitMessage), 'Commit criado.')) p.commitMessage = ''
  }

  async function discard(c: GitChange) {
    const isNew = c.code === '?'
    const text = isNew
      ? 'O arquivo é novo e vai para a Lixeira.'
      : 'Uma cópia fica guardada por 30 dias em "Recuperar descartes".'
    if (await confirm(`Descartar ${c.path}?`, text, 'Descartar', true)) {
      await run('discard', p.fs.versions.discard([{ path: c.path, oldPath: c.oldPath }]))
    }
  }

  async function pull(e: MouseEvent) {
    openMenu(e, [
      { label: 'Pull com merge', run: () => sync('pull', () => p.fs.gh.update(false), 'Pull concluído.') },
      { label: 'Pull com rebase', run: () => sync('pull', () => p.fs.gh.update(true), 'Pull concluído.') },
      { label: 'Só fetch', run: () => sync('pull', () => p.fs.gh.fetch(), 'Fetch concluído.') },
    ])
  }
  async function sync(name: string, job: () => Promise<void>, done: string) {
    await p.act(name, job, done)
    await refresh()
  }

  async function newBranch() {
    const name = await prompt('Nome da nova branch')
    if (name) await run('switch', p.fs.git.switch(name, true))
  }

  async function branches(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
    const b = await attempt(p.fs.git.branches())
    if (!b) return
    const entry = (label: string): MenuItem => ({
      label,
      checked: label === b.current,
      run: () => void run('switch', p.fs.git.switch(label, false)),
    })
    const items: MenuItem[] = [{ label: 'Nova branch…', run: newBranch }, { separator: true }, ...b.local.map(entry)]
    const remote = b.remote.filter((x) => !b.local.includes(x.slice(x.indexOf('/') + 1)))
    if (remote.length) items.push({ separator: true }, ...remote.map(entry))
    ui.menu = { x: r.left, y: r.bottom + 2, items }
  }

  const names: Record<string, string> = {
    M: 'Modificado', A: 'Adicionado', D: 'Excluído', R: 'Renomeado', C: 'Copiado', U: 'Conflito', '?': 'Novo',
  }
  const letter = (c: GitChange) => (c.code === '?' ? 'N' : c.code)

  function changeMenu(e: MouseEvent, c: GitChange) {
    openMenu(e, [
      { label: 'Abrir comparação', run: () => p.openDiff(c, false) },
      { label: 'Abrir arquivo', run: () => p.openFile(c.path) },
    ])
  }
</script>

{#snippet group(title: string, list: GitChange[], staged: boolean)}
  {#if list.length}
    <div class="gh">
      <span class="grow kicker">{title} <span class="tnum">{list.length}</span></span>
      {#if staged}
        <button class="ib" aria-label="Retirar tudo" title="Retirar tudo (unstage)" onclick={() => run('stage', p.fs.git.unstage(paths(list)))}><Icon name="minus" size={15} /></button>
      {:else}
        <button class="ib" aria-label="Preparar tudo" title="Preparar tudo (stage)" onclick={() => run('stage', p.fs.git.stage(paths(list)))}><Icon name="plus" size={15} /></button>
      {/if}
    </div>
    {#each list as c (c.path)}
      <div class="item" role="presentation" oncontextmenu={(e) => changeMenu(e, c)}>
        <button class="open" title={c.oldPath ? `${c.oldPath} → ${c.path}` : c.path} onclick={() => p.openDiff(c, staged)}>
          <span class="ell">{c.path.split('/').pop()}</span>
          <span class="ell muted dir">{c.path.split('/').slice(0, -1).join('/')}</span>
        </button>
        {#if staged}
          <button class="ib act" aria-label="Retirar {c.path}" title="Retirar (unstage)" onclick={() => run('stage', p.fs.git.unstage(paths([c])))}><Icon name="minus" size={15} /></button>
        {:else}
          <button class="ib act" aria-label="Descartar {c.path}" title="Descartar" onclick={() => discard(c)}><Icon name="undo" size={14} /></button>
          <button class="ib act" aria-label="Preparar {c.path}" title="Preparar (stage)" onclick={() => run('stage', p.fs.git.stage(paths([c])))}><Icon name="plus" size={15} /></button>
        {/if}
        <span class="code c{letter(c)}" title={names[c.code]}>{letter(c)}</span>
      </div>
    {/each}
  {/if}
{/snippet}

<div class="panel-head">
  <span class="grow">Source control</span>
  {#if st?.isRepo}
    <button class="ib" aria-label="Pull" title="Pull" disabled={!!busy || !st.upstream} onclick={pull}><Icon name="arrowdown" size={15} /></button>
    <button class="ib" aria-label="Push" title="Push" disabled={!!busy} onclick={() => sync('push', () => p.fs.gh.send(), 'Push concluído.')}><Icon name="up" size={15} /></button>
    <button class="ib" aria-label="Atualizar" title="Atualizar" onclick={refresh}><Icon name="refresh" size={14} /></button>
  {/if}
</div>
{#if error}
  <p class="empty">{error}</p>
{:else if st && !st.isRepo}
  <div class="empty">
    <p>Esta pasta não é um repositório git.</p>
    <button class="btn" style:margin-top="10px" onclick={() => run('init', p.fs.git.init())}>Criar repositório</button>
  </div>
{:else if st}
  <div class="box">
    <button class="btn branch" onclick={branches}>
      <Icon name="git" size={14} /><span class="ell grow">{st.branch}</span>
      {#if st.ahead || st.behind}<span class="muted tnum" title="Commits à frente e atrás do remoto">{st.ahead}↑ {st.behind}↓</span>{/if}
      <Icon name="down" size={12} />
    </button>
    <textarea class="field" rows="3" bind:value={p.commitMessage} placeholder="Mensagem do commit (Ctrl+Enter)" aria-label="Mensagem do commit"
      onkeydown={(e) => { if (e.ctrlKey && e.key === 'Enter' && p.commitMessage.trim()) void commit() }}></textarea>
    <button class="btn primary" disabled={!!busy || !p.commitMessage.trim() || !(st.staged.length + st.unstaged.length)} onclick={commit}>
      {busy === 'commit' ? 'Criando…' : 'Commit'}
    </button>
  </div>
  <div class="scroll">
    {@render group('Preparadas', st.staged, true)}
    {@render group('Alterações', st.unstaged, false)}
    {#if !st.staged.length && !st.unstaged.length}<p class="empty">Nenhuma alteração.</p>{/if}
  </div>
{/if}

<style>
  .box { display: grid; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--border); }
  .branch { display: flex; align-items: center; gap: 6px; text-align: left; min-width: 0; font-family: var(--font-mono); font-size: 12px; }
  textarea { resize: vertical; min-height: 52px; }
  .gh { display: flex; align-items: center; height: 30px; padding: 0 8px 0 12px; }
  .open { flex: 1; min-width: 0; height: 100%; display: flex; align-items: center; gap: 7px; text-align: left; }
  .dir { font-size: 11.5px; color: var(--text-3); }
  .code { width: 16px; text-align: center; font-family: var(--font-mono); font-weight: 600; font-size: 11.5px; color: var(--warn); }
  .cA, .cN { color: var(--ok); }
  .cD, .cU { color: var(--down); }
</style>
