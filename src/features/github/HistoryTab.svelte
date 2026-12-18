<script lang="ts">
  import type { Project } from '../../stores/app.svelte'
  import type { Change, Version } from '../../stores/types'
  import { ago, kinds, mode, tip, w } from '../../stores/text.svelte'
  import { attempt, confirm } from '../../stores/ui.svelte'
  import Icon from '../../ui/Icon.svelte'

  let { p }: { p: Project } = $props()
  let list = $state<Version[]>([])
  let more = $state(false)
  let loaded = $state(false)
  let open = $state<string | null>(null)
  let files = $state<Change[]>([])

  async function load(skip = 0) {
    const r = await attempt(p.fs.versions.history(skip))
    if (!r) return
    list = skip ? [...list, ...r] : r
    more = r.length === 60
    loaded = true
  }
  // Recarrega quando há versões novas, envios ou troca de linha.
  const stamp = $derived(p.git && [p.git.isRepo, p.git.line, p.git.canUndo, p.git.toSend, p.git.toReceive, p.git.operation, p.busy].join('|'))
  $effect(() => {
    void stamp
    if (p.git?.isRepo && !p.busy) void load()
  })

  async function toggle(v: Version) {
    if (open === v.id) return void (open = null)
    files = (await attempt(p.fs.versions.files(v.id))) ?? []
    open = v.id
  }
  async function goBack(v: Version) {
    const ok = await confirm(`Voltar a "${v.title}"?`, 'Os arquivos ficam como estavam nessa versão, e isso vira uma versão nova. Nada do histórico é apagado: dá para voltar de novo.', 'Voltar a esta versão')
    if (ok) await p.act('back', () => p.fs.versions.goBack(v.id), 'Pronto. Uma nova versão foi criada com o conteúdo antigo.')
  }
</script>

<div class="scroll">
  {#each list as v, i (v.id)}
    <div class="v" class:open={open === v.id}>
      <button class="head" aria-expanded={open === v.id} onclick={() => toggle(v)}>
        <span class="t">{v.title}</span>
        <span class="muted">{v.author}, <span title={new Date(v.at).toLocaleString('pt-BR')}>{ago(v.at)}</span>{#if mode.advanced}{' '}<code>{v.id.slice(0, 7)}</code>{/if}{#if !v.sent && p.git?.hasRemote}{' '}<span class="tag">não enviada</span>{/if}</span>
      </button>
      {#if open === v.id}
        {#if v.description}<p class="desc">{v.description}</p>{/if}
        {#each files as c (c.path)}
          <button class="item" title={c.path} onclick={() => p.openVersionFile(v.id, v.title, c)}>
            <span class="ell grow">{c.path}</span><span class="muted" title={kinds[c.kind]?.label}>{kinds[c.kind]?.letter}</span>
          </button>
        {:else}<p class="desc muted">Sem arquivos alterados nesta versão.</p>{/each}
        {#if i > 0}
          <button class="btn back" title={tip('goBack')} disabled={!!p.busy} onclick={() => goBack(v)}><Icon name="undo" size={13} /> {w('goBack')}</button>
        {/if}
      {/if}
    </div>
  {:else}
    {#if loaded || (p.git && !p.git.isRepo)}<p class="empty">Nenhuma versão ainda. Quando você salvar a primeira, ela aparece aqui.</p>{/if}
  {/each}
  {#if more}<button class="btn back" onclick={() => load(list.length)}>Mostrar mais antigas</button>{/if}
</div>

<style>
  .v { border-bottom: 1px solid var(--border); }
  .v.open { background: var(--surface-2); padding-bottom: 10px; }
  .head { display: grid; gap: 2px; width: 100%; padding: 8px 12px; text-align: left; transition: background-color 120ms ease; }
  .head:hover { background: var(--surface-2); }
  .t { overflow-wrap: anywhere; font-weight: 500; }
  .head .muted { font-size: 11.5px; color: var(--text-3); }
  .tag { color: var(--warn); }
  code { font: 11px var(--font-mono); user-select: text; color: var(--text-2); }
  .desc { padding: 0 12px 6px; white-space: pre-wrap; overflow-wrap: anywhere; color: var(--text-2); font-size: 12.5px; }
  .back { display: inline-flex; align-items: center; gap: 6px; margin: 8px 12px 0; }
</style>
