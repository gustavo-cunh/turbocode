<script lang="ts">
  import { app, type Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import { openChats } from '../stores/chat.svelte'
  import { attempt } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'
  import StatusDot from '../ui/StatusDot.svelte'
  import ChatView from './ChatView.svelte'
  import TerminalView from './TerminalView.svelte'
  import EditorPane from './EditorPane.svelte'
  import PreviewPane from './PreviewPane.svelte'

  let { p }: { p: Project } = $props()
  const cols = $derived(p.panes.length < 2 ? 1 : p.panes.length <= 4 ? 2 : 3)
  const fmtTok = (n: number) => (n >= 1000 ? `${Math.round(n / 1000)}k` : String(n))
</script>

{#if p.panes.length === 0}
  <div class="none">
    <div class="mgk-card mgk-ticks empty-card">
      <span class="mgk-tick-tr" aria-hidden="true"></span>
      <span class="mgk-tick-bl" aria-hidden="true"></span>
      <span class="kicker">WORKSPACE ATIVO</span>
      <h2>{p.ws.name}</h2>
      <p class="muted">Inicie um agente ou abra um arquivo pela barra lateral.</p>
      <div class="row quick">
        {#each app.agents.filter((a) => app.detected[a.id]?.path) as a}
          <button class="btn" onclick={() => p.create(a.id, { beside: true })}>{a.name}</button>
        {/each}
        <button class="btn" onclick={() => p.openPreview()}><Icon name="globe" size={13} /> Browser LIVE</button>
      </div>
    </div>
  </div>
{:else}
  <div class="grid" style:grid-template-columns="repeat({cols}, minmax(0, 1fr))">
    {#each p.panes as pane, i (pane.kind === 'session' ? pane.id : pane.kind)}
      <div class="pane" class:focused={p.focused === i && p.panes.length > 1}
        style:grid-column={i === p.panes.length - 1 ? `span ${cols - (i % cols)}` : ''}
        role="presentation" onpointerdowncapture={() => (p.focused = i)} onfocusin={() => (p.focused = i)}>
        {#if pane.kind === 'editor'}
          <EditorPane {p} onclose={() => p.closePane(i)} />
        {:else if pane.kind === 'preview'}
          <PreviewPane {p} url={pane.url} onurl={(url) => (p.panes[i] = { kind: 'preview', url })} onclose={() => p.closePane(i)} />
        {:else}
          {@const s = p.session(pane.id)}
          {#if s}
            {@const a = app.agent(s.agentId)}
            {@const prof = app.profile(s.profileId)}
            {@const used = openChats.get(s.id)?.meta.usage.used ?? 0}
            <div class="head">
              <span class="ag-icon" style:color={a?.color}>{a?.icon ?? 'A'}</span>
              <span class="role-pill ell" style:--c={a?.color ?? 'var(--blood-400)'}>{s.title}</span>
              {#if a && app.multiAccount(a)}<span class="badge ell" style:--c={prof.color}>{prof.name}</span>{/if}
              <span class="grow"></span>
              {#if used > 0}<span class="tok tnum" title="Tokens no contexto">{fmtTok(used)}</span>{/if}
              <StatusDot status={s.status} />
              {#if a?.chat}
                <button class="ib" aria-label={s.chat ? 'Abrir no terminal' : 'Abrir como chat'} title={s.chat ? 'Abrir esta conversa no terminal' : 'Abrir esta conversa como chat'}
                  onclick={() => p.setChat(s, !s.chat)}><Icon name={s.chat ? 'terminal' : 'chat'} size={14} /></button>
              {/if}
              {#if p.running(s)}
                <button class="ib" aria-label="Parar {s.title}" title="Parar" onclick={() => attempt(api.stopSession(s.id))}><Icon name="stop" size={14} /></button>
              {/if}
              <button class="ib" aria-label="Fechar painel" title="Fechar painel (a sessão continua)" onclick={() => p.closePane(i)}><Icon name="close" size={14} /></button>
            </div>
            {#key `${s.id}:${p.runs[s.id] ?? 0}:${s.chat}`}
              {#if s.chat}<ChatView {p} {s} focused={p.focused === i} />{:else}<TerminalView {p} {s} focused={p.focused === i} />{/if}
            {/key}
          {/if}
        {/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .none { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; padding: 24px; min-height: 0; }
  .empty-card { display: flex; flex-direction: column; align-items: center; gap: 8px; text-align: center; padding: 24px 28px; max-width: 460px; width: 100%; }
  .empty-card h2 { font-size: 16px; font-weight: 600; letter-spacing: -0.02em; }
  .quick { flex-wrap: wrap; justify-content: center; margin-top: 8px; }
  .grid { flex: 1; min-height: 0; display: grid; grid-auto-rows: minmax(0, 1fr); gap: 1px; background: var(--border); }
  .pane { display: flex; flex-direction: column; min-width: 0; min-height: 0; background: var(--bg); position: relative; }
  .pane.focused::after { content: ''; position: absolute; inset: 0 0 auto; height: 2px; background: var(--blood-500); z-index: 2; }
  .head { display: flex; align-items: center; gap: 7px; height: 36px; flex: none; padding: 0 6px 0 10px; background: var(--surface-1); border-bottom: 1px solid var(--border); }
  .ag-icon { font-family: var(--font-mono); font-size: 12px; font-weight: 700; flex: none; }
  .role-pill {
    padding: 2px 8px; border-radius: 6px; font-family: var(--font-mono); font-size: 11px; font-weight: 600;
    color: var(--c); background: color-mix(in srgb, var(--c) 14%, transparent);
    border: 1px solid color-mix(in srgb, var(--c) 38%, transparent); max-width: 170px;
  }
  .tok { font-size: 11px; color: var(--ok); font-weight: 600; flex: none; }
</style>