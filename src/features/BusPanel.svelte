<script lang="ts">
  import { onMount } from 'svelte'
  import type { Project } from '../stores/app.svelte'
  import { api } from '../stores/api'

  let { p }: { p: Project } = $props()
  let always = $state(false)
  let list: HTMLDivElement
  onMount(async () => (always = (await api.setting('bus.alwaysConfirm')) === '1'))
  $effect(() => {
    void p.bus.length
    list.scrollTop = list.scrollHeight
  })
  const kinds: Record<string, string> = {
    message: 'mensagem', reply: 'resposta', confirm: 'aguardando você', denied: 'recusada', blocked: 'bloqueada',
  }
  const time = (ms: number) => new Date(ms).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit', second: '2-digit' })
</script>

<label class="opt"><input type="checkbox" bind:checked={always} onchange={() => api.setSetting('bus.alwaysConfirm', always ? '1' : null)} />
  Confirmar toda mensagem, e não só as que parecem destrutivas</label>
<div class="scroll log" bind:this={list}>
  {#each p.bus as e (e.id)}
    <div class="e">
      <time class="muted">{time(e.at)}</time>
      <strong>{e.from}</strong><span class="muted">para</span><strong>{e.to}</strong>
      <span class="k {e.kind}">{kinds[e.kind] ?? e.kind}</span>
      <p>{e.text}</p>
    </div>
  {:else}
    <p class="empty">Nenhuma conversa ainda. Peça a um agente, por exemplo: "use o editorpromax para pedir ao OpenCode que revise este arquivo".</p>
  {/each}
</div>

<style>
  .opt { display: flex; align-items: center; gap: 6px; padding: 6px 12px; color: var(--muted); }
  .log { padding: 0 12px 10px; user-select: text; }
  .e { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 7px; padding: 5px 0; border-top: 1px solid #24282d; }
  .e p { flex-basis: 100%; white-space: pre-wrap; overflow-wrap: anywhere; color: #bcc3ca; max-height: 160px; overflow: auto; }
  time { font: 11px var(--mono); }
  .k { font-size: 11px; color: var(--muted); }
  .k.reply { color: var(--accent); }
  .k.confirm { color: var(--wait); }
  .k.denied, .k.blocked { color: var(--bad); }
</style>