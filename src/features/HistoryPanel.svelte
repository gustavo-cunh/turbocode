<script lang="ts">
  import { app, type Project } from '../stores/app.svelte'
  import type { Conversation } from '../stores/types'
  import { attempt } from '../stores/ui.svelte'
  import { api } from '../stores/api'

  let { p }: { p: Project } = $props()
  let query = $state('')
  let deep = $state(false)
  let agent = $state('')
  let list = $state<Conversation[]>([])
  let errors = $state<string[]>([])
  let busy = $state(true)
  let seq = 0

  $effect(() => {
    const args = [query, deep] as const
    const mine = ++seq
    busy = true
    const t = setTimeout(async () => {
      const r = await attempt(api.history(p.ws.id, ...args))
      if (mine !== seq) return
      list = r?.[0] ?? []
      errors = r?.[1] ?? []
      busy = false
    }, query ? 300 : 0)
    return () => clearTimeout(t)
  })

  const shown = $derived(list.filter((c) => !agent || c.agentId === agent))
  const when = (ms: number) => {
    const d = new Date(ms)
    return d.toDateString() === new Date().toDateString()
      ? d.toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' })
      : d.toLocaleDateString('pt-BR', { day: '2-digit', month: 'short', year: '2-digit' })
  }
</script>

<div class="panel-head">Histórico</div>
<div class="box">
  <input class="field" bind:value={query} placeholder="Buscar conversas deste projeto" aria-label="Buscar conversas" />
  <div class="row">
    <select class="field" bind:value={agent} aria-label="Agente">
      <option value="">Todos os agentes</option>
      {#each app.agents.filter((a) => a.history) as a}<option value={a.id}>{a.name}</option>{/each}
    </select>
    <label title="Vale para Claude Code e Codex. Nos outros, a busca cobre título e prévia."><input type="checkbox" bind:checked={deep} /> No texto</label>
  </div>
</div>
<div class="scroll">
  {#each errors as e}<p class="empty bad">{e}</p>{/each}
  {#each shown as c (c.agentId + c.profileId + c.id)}
    {@const a = app.agent(c.agentId)}
    {@const prof = app.profile(c.profileId)}
    <button class="c" onclick={() => p.openChat(c)}>
      <span class="row"><strong class="ell grow">{c.title || 'Sem título'}</strong><span class="muted tnum when">{when(c.updatedAt)}</span></span>
      <span class="row">
        <span style:color={a?.color}>{a?.name}</span>
        {#if a && app.multiAccount(a)}<span class="badge ell" style:--c={prof.color}>{prof.name}</span>{/if}
      </span>
    </button>
  {/each}
  {#if busy}
    <p class="empty">Lendo conversas…</p>
  {:else if !shown.length}
    <p class="empty">{query ? 'Nada encontrado.' : 'Nenhuma conversa neste projeto ainda.'}</p>
  {/if}
</div>

<style>
  .box { display: grid; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--border); }
  label { display: flex; align-items: center; gap: 5px; white-space: nowrap; color: var(--text-2); font-size: 12px; }
  label input { accent-color: var(--blood-500); }
  .c { display: grid; grid-template-columns: minmax(0, 1fr); gap: 3px; width: 100%; padding: 8px 12px; text-align: left; border-bottom: 1px solid var(--border); transition: background-color 120ms ease; }
  .c:hover { background: var(--surface-2); }
  .c strong { font-weight: 600; font-size: 13px; color: var(--text); }
  .when { font-size: 11px; color: var(--text-3); }
  .bad { color: var(--down); }
</style>
