<script lang="ts">
  import type { Project } from '../stores/app.svelte'
  import type { SearchHit } from '../stores/types'
  import { attempt, confirm, toast } from '../stores/ui.svelte'

  let { p }: { p: Project } = $props()
  let query = $state('')
  let replaceText = $state('')
  let showReplace = $state(false)
  let regex = $state(false)
  let matchCase = $state(false)
  let hits = $state<SearchHit[]>([])
  let error = $state('')
  let busy = $state(false)
  let replacing = $state(false)
  let seq = 0

  async function replaceAll() {
    if (!query || !groups.length || replacing) return
    const ok = await confirm(
      `Substituir em ${groups.length} ${groups.length === 1 ? 'arquivo' : 'arquivos'}?`,
      `Substituir "${query}" por "${replaceText}" em ${hits.length} ocorrências.`,
      'Substituir tudo',
      true,
    )
    if (!ok) return
    replacing = true
    let count = 0
    try {
      const flags = matchCase ? 'g' : 'gi'
      const pattern = regex ? new RegExp(query, flags) : new RegExp(query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), flags)
      for (const [path] of groups) {
        const f = await attempt(p.fs.read(path))
        if (!f) continue
        const next = f.text.replace(pattern, replaceText)
        if (next === f.text) continue
        await attempt(p.fs.write(path, next, null))
        count += 1
      }
      toast(`Substituição concluída em ${count} ${count === 1 ? 'arquivo' : 'arquivos'}.`)
      void p.syncDisk()
      const q = query
      query = ''
      query = q
    } finally {
      replacing = false
    }
  }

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

<div class="panel-head">
  <span class="grow">Buscar</span>
  <button class="tiny-btn" class:on={showReplace} onclick={() => (showReplace = !showReplace)}>Substituir</button>
</div>
<div class="box">
  <!-- svelte-ignore a11y_autofocus -->
  <input class="field" bind:value={query} placeholder="Texto nos arquivos" aria-label="Texto nos arquivos" autofocus />
  {#if showReplace}
    <div class="row rep-row">
      <input class="field grow" bind:value={replaceText} placeholder="Substituir por..." aria-label="Substituir por" />
      <button class="btn primary rep-btn" disabled={!query || !hits.length || replacing} onclick={replaceAll}>
        {replacing ? '…' : 'Tudo'}
      </button>
    </div>
  {/if}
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
  .tiny-btn {
    padding: 2px 7px; border-radius: 5px; border: 1px solid var(--border-strong); background: var(--surface-2);
    font-size: 10px; color: var(--text-2); text-transform: uppercase; letter-spacing: 0.06em;
  }
  .tiny-btn.on { background: var(--blood-900); border-color: color-mix(in srgb, var(--blood-500) 60%, transparent); color: var(--text); }
  .box { padding: 10px 12px; display: flex; flex-wrap: wrap; gap: 6px 14px; border-bottom: 1px solid var(--border); }
  .rep-row { width: 100%; }
  .rep-btn { padding: 6px 10px; }
  label { display: flex; align-items: center; gap: 5px; color: var(--text-2); font-size: 12px; }
  label input { accent-color: var(--blood-500); }
  .file { padding: 8px 12px 2px; font-weight: 600; font-size: 12.5px; color: var(--text); }
  .n { min-width: 28px; text-align: right; font: 11px var(--font-mono); color: var(--text-3); }
  .code { font: 12px var(--font-mono); }
</style>
