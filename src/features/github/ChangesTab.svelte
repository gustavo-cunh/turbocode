<script lang="ts">
  import type { Project } from '../../stores/app.svelte'
  import type { Backup, Change, Kept } from '../../stores/types'
  import { gh } from '../../stores/github.svelte'
  import { ago, kinds, plural, tip, w } from '../../stores/text.svelte'
  import { confirm, openMenu } from '../../stores/ui.svelte'
  import Icon from '../../ui/Icon.svelte'
  import Hint from './Hint.svelte'
  import { next } from './actions'

  let { p }: { p: Project } = $props()
  const g = $derived(p.git)
  const list = $derived(g?.changes ?? [])
  const chosen = $derived(list.filter((c) => !p.skipped.includes(c.path)))
  const blocked = $derived(!!g?.operation || list.some((c) => c.kind === 'conflict'))
  let kept = $state<Kept[]>([])
  let backups = $state<Backup[]>([])
  let showBackups = $state(false)

  async function extras() {
    if (!p.git?.isRepo) return
    kept = await p.fs.versions.kept().catch(() => [])
    backups = await p.fs.versions.backups().catch(() => [])
  }
  // A cada mudança de situação (inclusive de linha), as listas de baixo podem ter mudado.
  $effect(() => {
    void p.git
    void extras()
  })

  const paths = (l: Change[]) => l.flatMap((c) => (c.oldPath ? [c.path, c.oldPath] : [c.path]))
  const refs = (l: Change[]) => l.map((c) => ({ path: c.path, oldPath: c.oldPath }))

  async function save() {
    const { title, description } = p.draft
    const ok = await p.act('save', () => p.fs.versions.save(paths(chosen), title, description).then(() => true), 'Versão salva.')
    if (ok) p.draft = { title: '', description: '' }
  }
  async function undo() {
    const m = await p.act('undo', () => p.fs.versions.undo(), 'Versão desfeita. As alterações voltaram para a lista.')
    if (m && !p.draft.title.trim()) p.draft = { title: m.title, description: m.description }
    void extras()
  }
  async function discard(l: Change[]) {
    const what = l.length === 1 ? l[0].path : plural(l.length, 'arquivo', 'arquivos')
    const ok = await confirm(`Descartar o que mudou em ${what}?`, 'O que você fez desde a última versão sai do projeto. Uma cópia fica guardada por 30 dias em "Recuperar descartes".', 'Descartar', true)
    if (!ok) return
    await p.act('discard', () => p.fs.versions.discard(refs(l)), 'Descartado. Dá para recuperar por 30 dias.')
    void extras()
  }
  async function keep() {
    await p.act('keep', () => p.fs.versions.keep(), 'Alterações guardadas para depois.')
    void extras()
  }
  async function bringBack(k: Kept) {
    await p.act('keep', () => p.fs.versions.restoreKept(k.id), 'Alterações de volta ao projeto.')
    void extras()
  }
  async function recover(b: Backup) {
    await p.act('recover', () => p.fs.versions.restoreBackup(b.id), 'Alterações recuperadas.')
    void extras()
  }
  function toggle(c: Change) {
    p.skipped = p.skipped.includes(c.path) ? p.skipped.filter((x) => x !== c.path) : [...p.skipped, c.path]
  }
  const toggleAll = () => (p.skipped = chosen.length === list.length ? list.map((c) => c.path) : [])
  function menu(e: MouseEvent, c: Change) {
    openMenu(e, [
      { label: 'Ver o que mudou', run: () => void p.openChange(c) },
      ...(c.kind === 'removed' ? [] : [{ label: 'Abrir arquivo', run: () => void p.openFile(c.path) }]),
      { separator: true },
      { label: `${w('discard')}…`, danger: true, run: () => void discard([c]) },
    ])
  }
</script>

{#if p.gitError}
  <p class="empty">{p.gitError.startsWith('@OWNERSHIP') ? 'Esta pasta pertence a outro usuário do Windows. Copie o projeto para uma pasta sua.' : 'Não foi possível ler a situação do projeto.'}</p>
{:else if g && !g.isRepo}
  <div class="empty">
    <p>Este projeto ainda não guarda versões. Com elas você vê o que mudou e pode voltar atrás quando quiser.</p>
    <button class="btn primary" style:margin-top="10px" onclick={() => next(p, 'start')}>Começar</button>
  </div>
{:else if g}
  {#if g.strangeEmail}
    <button class="note" onclick={() => gh.chooseAccount(p)}>Suas versões aqui saem com o e-mail {g.email}, que não é de nenhuma conta conectada. <u>Corrigir</u></button>
  {/if}
  {#if blocked}
    <button class="note bad" onclick={() => p.openConflicts()}>Há mudanças que se chocam. Resolva-as antes de salvar. <u>Resolver</u></button>
  {:else if list.length}
    <form class="box" onsubmit={(e) => { e.preventDefault(); void save() }}>
      <Hint id="save">Uma versão é uma foto do projeto. Marque os arquivos, diga em uma frase o que mudou e salve: dá para voltar a ela depois.</Hint>
      <input id="version-title" class="field" bind:value={p.draft.title} placeholder={w('title')} aria-label={w('title')} maxlength="120" autocomplete="off" />
      {#if p.draft.title || p.draft.description}
        <textarea class="field" rows="2" bind:value={p.draft.description} placeholder="Mais detalhes (opcional)" aria-label="Mais detalhes"
          onkeydown={(e) => { if (e.ctrlKey && e.key === 'Enter') void save() }}></textarea>
      {/if}
      <button class="btn primary" title={tip('save')} disabled={!!p.busy || !p.draft.title.trim() || !chosen.length}>
        {p.busy === 'save' ? 'Salvando…' : w('save')}
      </button>
    </form>
  {/if}
  <div class="scroll">
    {#if list.length}
      <div class="all">
        <label class="grow"><input type="checkbox" checked={chosen.length === list.length} indeterminate={chosen.length > 0 && chosen.length < list.length} onchange={toggleAll} />
          {chosen.length === list.length ? plural(list.length, 'arquivo alterado', 'arquivos alterados') : `${chosen.length} de ${list.length} marcados`}</label>
        {#if !blocked}
          <button class="ib" aria-label="Mais ações" title="Guardar ou descartar" onclick={(e) => openMenu(e, [
            { label: `${w('keep')} (tudo)`, run: () => void keep() },
            { label: `${w('discard')} (${chosen.length === list.length ? 'tudo' : 'marcados'})…`, danger: true, run: () => void (chosen.length && discard(chosen)) },
          ])}><Icon name="down" size={14} /></button>
        {/if}
      </div>
      {#each list as c (c.path)}
        <div class="item" role="presentation" oncontextmenu={(e) => menu(e, c)}>
          <input type="checkbox" checked={!p.skipped.includes(c.path)} onchange={() => toggle(c)} aria-label="Incluir {c.path}" />
          <button class="open" title={c.oldPath ? `${c.oldPath} → ${c.path}` : c.path} onclick={() => p.openChange(c)}>
            <span class="ell">{c.path.split('/').pop()}</span>
            <span class="ell muted dir">{c.path.split('/').slice(0, -1).join('/')}</span>
          </button>
          {#if c.kind !== 'conflict'}<button class="ib act" aria-label="Descartar {c.path}" title={w('discard')} onclick={() => discard([c])}><Icon name="undo" size={14} /></button>{/if}
          <span class="kind {c.kind}" title={kinds[c.kind]?.label}>{kinds[c.kind]?.letter}</span>
        </div>
      {/each}
    {:else if !blocked}
      <p class="empty">Nada mudou desde a última versão.</p>
    {/if}

    {#if kept.length}
      <h3>Guardado para depois</h3>
      {#each kept as k (k.id)}
        <div class="extra"><span class="grow">{k.text}<br /><span class="muted">{ago(k.at)}</span></span>
          <button class="btn" disabled={!!p.busy || blocked} onclick={() => bringBack(k)}>Trazer de volta</button></div>
      {/each}
    {/if}
    {#if backups.length}
      <h3><button class="fold" aria-expanded={showBackups} onclick={() => (showBackups = !showBackups)}><Icon name={showBackups ? 'down' : 'chevron'} size={12} /> Recuperar descartes ({backups.length})</button></h3>
      {#if showBackups}
        {#each backups as b (b.id)}
          <div class="extra"><span class="grow ell" title={b.files.join('\n')}>{b.files.slice(0, 2).map((f) => f.split('/').pop()).join(', ')}{b.files.length > 2 ? ` e mais ${b.files.length - 2}` : ''}<br /><span class="muted">{ago(b.at)}</span></span>
            <button class="btn" disabled={!!p.busy || blocked} onclick={() => recover(b)}>Recuperar</button></div>
        {/each}
      {/if}
    {/if}
  </div>
  {#if g.canUndo !== null && !blocked}
    <div class="last">
      <span class="grow ell" title={g.canUndo}>Última versão: {g.canUndo}</span>
      <button class="btn" title={tip('undo')} disabled={!!p.busy} onclick={undo}>Desfazer</button>
    </div>
  {/if}
{/if}

<style>
  .box { display: grid; gap: 8px; padding: 10px 12px; }
  textarea { resize: vertical; min-height: 46px; }
  .note {
    display: block; width: calc(100% - 24px); margin: 0 12px 10px; padding: 8px 10px; text-align: left;
    border-radius: var(--radius-control); border: 1px solid var(--warn-border); background: var(--warn-bg); color: var(--warn); font-size: 12.5px;
  }
  .note.bad { border-color: var(--down-border); background: var(--down-bg); color: var(--down); }
  .all { display: flex; align-items: center; height: 30px; padding: 0 8px 0 12px; border-top: 1px solid var(--border); }
  label { display: flex; align-items: center; gap: 8px; }
  input[type='checkbox'] { margin: 0; width: 14px; height: 14px; flex: none; accent-color: var(--blood-500); }
  .open { flex: 1; min-width: 0; height: 100%; display: flex; align-items: center; gap: 7px; text-align: left; padding-left: 2px; }
  .dir { font-size: 11.5px; color: var(--text-3); }
  .kind { width: 16px; text-align: center; font-family: var(--font-mono); font-weight: 600; font-size: 11.5px; color: var(--warn); }
  .kind.new { color: var(--ok); }
  .kind.removed, .kind.conflict { color: var(--down); }
  h3 { padding: 14px 12px 4px; font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.1em; text-transform: uppercase; color: var(--text-3); }
  .fold { display: flex; align-items: center; gap: 4px; font-weight: 600; }
  .extra { display: flex; align-items: center; gap: 8px; padding: 5px 12px; }
  .extra .btn, .last .btn { padding: 3px 9px; }
  .last { display: flex; align-items: center; gap: 8px; padding: 8px 12px; border-top: 1px solid var(--border); color: var(--text-2); }
  .last .btn { color: var(--text); }
</style>
