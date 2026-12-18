<script lang="ts">
  import type { Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import type { AgentCommand } from '../stores/types'

  let { p }: { p: Project } = $props()
  let commands = $state<AgentCommand[]>([])
  let list: HTMLDivElement
  let last = ''

  $effect(() => {
    const read = async () => {
      const now = await api.agentCommands(p.ws.id)
      const text = JSON.stringify(now)
      if (text === last) return
      last = text
      // Só acompanha o fim se o usuário já estava nele.
      const atEnd = list.scrollHeight - list.scrollTop - list.clientHeight < 40
      commands = now
      if (atEnd) requestAnimationFrame(() => (list.scrollTop = list.scrollHeight))
    }
    void read().catch(() => {})
    // Sem `poll`: com o foco na página do navegador embutido, ele acharia que ninguém está olhando.
    const timer = setInterval(() => !document.hidden && void read().catch(() => {}), 1000)
    return () => clearInterval(timer)
  })
  const status: Record<string, string> = { running: 'em execução', done: 'terminou', failed: 'falhou' }
</script>

<div class="scroll log" bind:this={list}>
  {#each commands as c (c.id)}
    <div class="c">
      <div class="top">
        <strong>{c.agent}</strong>
        <code>&gt; {c.command}</code>
        <span class="st {c.status}">{status[c.status] ?? c.status}</span>
      </div>
      {#if c.output}<pre>{c.output}</pre>{/if}
    </div>
  {:else}
    <p class="empty">Aqui aparecem os comandos que os agentes rodam por conta própria nas conversas, com a saída de cada um.</p>
  {/each}
</div>

<style>
  .log { padding: 0 12px 10px; user-select: text; }
  .c { padding: 8px 0; border-top: 1px solid var(--border); }
  .c:first-child { border-top: 0; }
  .top { display: flex; align-items: baseline; gap: 10px; }
  strong { font-size: 12px; flex: none; }
  code { font: 12px/1.5 var(--font-mono); white-space: pre-wrap; overflow-wrap: anywhere; min-width: 0; flex: 1; }
  .st { font-size: 11px; color: var(--text-3); flex: none; }
  .st.done { color: var(--ok); }
  .st.failed { color: var(--down); }
  .st.running { color: var(--warn); }
  pre {
    margin: 6px 0 0; padding: 8px 10px; max-height: 260px; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere;
    font: 12px/1.5 var(--font-mono); color: var(--text-2); background: var(--code-bg); border-radius: var(--radius-control);
  }
</style>
