<script lang="ts">
  import type { Project } from '../../stores/app.svelte'
  import type { ConflictFile, Conflicts, GitDiff } from '../../stores/types'
  import { plural, sides, tip, w } from '../../stores/text.svelte'
  import { confirm } from '../../stores/ui.svelte'
  import { poll } from '../../stores/timing'
  import Icon from '../../ui/Icon.svelte'
  import DiffView from '../DiffView.svelte'

  let { p }: { p: Project } = $props()
  let c = $state<Conflicts | null>(null)
  /** Já resolvidos nesta tela: continuam na lista, marcados. */
  let done = $state<Record<string, string>>({})
  let files = $state<ConflictFile[]>([])
  let current = $state<string | null>(null)
  let diff = $state<GitDiff | null>(null)
  /** Abertos para edição manual: esperam o "Marcar como resolvido". */
  let editing = $state<string[]>([])

  const names = $derived(c && sides(c))
  const left = $derived(files.filter((f) => !done[f.path]).length)
  const file = $derived(files.find((f) => f.path === current))

  async function load() {
    const r = await p.fs.lines.conflicts().catch(() => null)
    if (!r) return
    c = r
    const open = new Set(r.files.map((f) => f.path))
    // Outro programa, ou um agente, também pode resolver.
    for (const f of files) if (!open.has(f.path) && !done[f.path]) done[f.path] = 'Resolvido'
    for (const path of open) delete done[path]
    files = [...r.files, ...files.filter((f) => !open.has(f.path))].sort((a, b) => a.path.localeCompare(b.path))
    if (!files.some((f) => f.path === current) || done[current!]) await pick(files.find((f) => !done[f.path])?.path ?? null)
  }
  async function pick(path: string | null) {
    current = path
    diff = null
    if (!path || done[path]) return
    const d = await p.fs.lines.conflictDiff(path).catch(() => null)
    if (current === path) diff = d
  }
  $effect(() => {
    void load()
    return poll(() => p.busy || load(), 3000)
  })

  async function resolve(f: ConflictFile, how: 'mine' | 'other' | 'manual', label: string) {
    const ok = await p.act('resolve', () => p.fs.lines.resolve(f.path, how).then(() => true))
    if (ok) {
      done[f.path] = label
      editing = editing.filter((e) => e !== f.path)
    }
    await load()
  }
  async function edit(f: ConflictFile) {
    if (!editing.includes(f.path)) editing.push(f.path)
    await p.openFile(f.path)
  }
  async function conclude() {
    const ok = await p.act('conclude', () => p.fs.lines.conclude().then(() => true), 'Pronto, as mudanças foram juntadas.')
    if (ok) void p.closeDoc('conflicts')
    else {
      files = []
      done = {}
      await load()
    }
  }
  async function cancel() {
    const ok = await confirm('Cancelar a junção?', 'O projeto volta a ficar como estava antes. As escolhas feitas nesta tela se perdem, mas nenhuma versão sua é apagada.', 'Cancelar a junção', true)
    if (ok && (await p.act('cancel', () => p.fs.lines.cancel().then(() => true), 'Junção cancelada.'))) void p.closeDoc('conflicts')
  }
  const about = (f: ConflictFile) =>
    !f.hasMine ? 'Você apagou este arquivo, mas ele foi alterado do outro lado.'
    : !f.hasOther ? 'Você alterou este arquivo, mas ele foi apagado do outro lado.'
    : 'As mesmas linhas foram alteradas dos dois lados.'
</script>

{#if c && names}
  <div class="top">
    <div class="grow">
      <h2 title={tip('conflicts')}>{w('conflicts')}</h2>
      <p class="muted">
        {#if files.length}Os dois lados mudaram as mesmas partes: escolha, em cada arquivo, o que deve ficar.
        {:else}Não há nada para resolver agora.{/if}
      </p>
    </div>
    {#if c.canCancel}<button class="btn" disabled={!!p.busy} onclick={cancel}>Cancelar a junção</button>{/if}
    {#if files.length || c.canCancel}
      <button class="btn primary" disabled={left > 0 || !!p.busy} onclick={conclude}>{left ? `Concluir (${left === 1 ? 'falta' : 'faltam'} ${left})` : 'Concluir'}</button>
    {/if}
  </div>
  <div class="body">
    <div class="list">
      {#each files as f (f.path)}
        <button class="item" class:sel={f.path === current} title={f.path} onclick={() => pick(f.path)}>
          {#if done[f.path]}<span class="ok"><Icon name="check" size={14} /></span>{:else}<span class="bad">!</span>{/if}
          <span class="ell grow">{f.path.split('/').pop()}</span>
        </button>
      {/each}
    </div>
    <div class="file">
      {#if file && done[file.path]}
        <p class="empty">{done[file.path]}. {left ? `${plural(left, 'arquivo ainda precisa', 'arquivos ainda precisam')} de você.` : 'Está tudo resolvido: clique em Concluir.'}</p>
      {:else if file}
        {@const f = file}
        <div class="choice">
          <p class="grow"><strong>{f.path}</strong><br /><span class="muted">{about(f)}</span></p>
          <button class="btn" disabled={!!p.busy} onclick={() => resolve(f, 'mine', 'Ficou a sua')}>{f.hasMine ? 'Ficar com a minha' : 'Deixar apagado'}</button>
          <button class="btn" disabled={!!p.busy} onclick={() => resolve(f, 'other', `Ficou: ${names.other.toLowerCase()}`)}>{f.hasOther ? names.takeOther : 'Apagar o arquivo'}</button>
          {#if editing.includes(f.path)}
            <button class="btn primary" disabled={!!p.busy} onclick={() => resolve(f, 'manual', 'Editado por você')}>Marcar como resolvido</button>
          {:else}
            <button class="btn" onclick={() => edit(f)}>Editar manualmente</button>
          {/if}
        </div>
        <div class="heads"><span>{names.mine}</span><span>{names.other}</span></div>
        {#if diff}{#key diff}<DiffView path={f.path} {diff} before={names.mine} after={names.other} columns />{/key}
        {:else}<p class="empty">Não dá para mostrar este arquivo lado a lado, mas você pode escolher um dos lados.</p>{/if}
      {:else if files.length}
        <p class="empty">Está tudo resolvido: clique em Concluir.</p>
      {/if}
    </div>
  </div>
{/if}

<style>
  .top { display: flex; align-items: center; gap: 8px; padding: 12px 14px; border-bottom: 1px solid var(--line); }
  h2 { font-size: 15px; }
  .body { flex: 1; min-height: 0; display: flex; }
  .list { width: 200px; flex: none; overflow: auto; border-right: 1px solid var(--line); padding: 6px 0; }
  .item { height: 30px; }
  .ok { color: var(--good); display: grid; width: 16px; }
  .bad { color: var(--bad); font-weight: 700; width: 16px; text-align: center; }
  .file { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .choice { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 10px 14px; }
  .choice p { min-width: 220px; overflow-wrap: anywhere; }
  .heads { display: grid; grid-template-columns: 1fr 1fr; padding: 4px 14px; background: var(--panel); font-weight: 600; font-size: 12px; }
</style>
