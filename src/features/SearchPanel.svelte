<script lang="ts">
  import type { Project } from '../stores/app.svelte'
  import type { SearchHit } from '../stores/types'

  let { p }: { p: Project } = $props()
  let query = $state('')
  let regex = $state(false)
  let matchCase = $state(false)
  let hits = $state<SearchHit[]>([])
  let error = $state('')
  let busy = $state(false)
  let seq = 0

  const groups = $derived.by(() => {
    const m = new Map<string, SearchHit[]>()
    for (const h of hits) {
      const list = m.get(h.path)
      if (list) list.push(h)
      else m.set(h.path, [h])
    }
    return [...m]
  })

  $effect(() => {
    const args = [query, regex, matchCase] as const
    const mine = ++seq
    busy = true
    const t = setTimeout(async () => {
      let found: SearchHit[] = []
      let failure = ''
      try {
        found = await p.fs.search(...args)
      } catch (e) {
        failure = String(e)
      }
      if (mine !== seq) return
      hits = found
      error = failure
      busy = false
    }, 250)
    return () => clearTimeout(t)
  })
</script>

<div class="panel-head">Buscar</div>
<div class="box">
  <!-- svelte-ignore a11y_autofocus -->
  <input class="field" bind:value={query} placeholder="Texto nos arquivos" aria-label="Texto nos arquivos" autofocus />
  <label><input type="checkbox" bind:checked={matchCase} /> Diferenciar maiúsculas</label>
  <label><input type="checkbox" bind:checked={regex} /> Expressão regular</label>
</div>
<div class="scroll">
  {#if error}
    <p class="empty">{error}</p>
  {:else if query && !busy && !hits.length}
    <p class="empty">Nada encontrado. Arquivos do .gitignore ficam de fora.</p>
  {/if}
  {#each groups as [path, list] (path)}
    <p class="file ell" title={path}>{path} <span class="muted tnum">{list.length}</span></p>
    {#each list as h}
      <button class="item" title={h.text} onclick={() => p.openFile(h.path, { line: h.line, column: h.column })}>
        <span class="muted n tnum">{h.line}</span><span class="ell code">{h.text.trim()}</span>
      </button>
    {/each}
  {/each}
  {#if hits.length >= 500}<p class="empty">Mostrando só os 500 primeiros.</p>{/if}
</div>

<style>
  .box { padding: 10px 12px; display: flex; flex-wrap: wrap; gap: 6px 14px; border-bottom: 1px solid var(--border); }
  label { display: flex; align-items: center; gap: 5px; color: var(--text-2); font-size: 12px; }
  label input { accent-color: var(--blood-500); }
  .file { padding: 8px 12px 2px; font-weight: 600; font-size: 12.5px; color: var(--text); }
  .n { min-width: 28px; text-align: right; font: 11px var(--font-mono); color: var(--text-3); }
  .code { font: 12px var(--font-mono); }
</style>
