<script lang="ts">
  import { app, type Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import { attempt, openMenu, type MenuItem } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'
  import StatusDot from '../ui/StatusDot.svelte'
  import AgentsPanel from './AgentsPanel.svelte'
  import OrchestratorView from './OrchestratorView.svelte'
  import ChatView from './ChatView.svelte'
  import TerminalView from './TerminalView.svelte'

  let { p }: { p: Project } = $props()

  const sessions = $derived(p.agentSessions)
  const active = $derived(sessions.find((s) => s.id === p.aiDock.sessionId) ?? sessions.at(-1))
  const activeAgent = $derived(active ? app.agent(active.agentId) : undefined)
  const activeProfile = $derived(active ? app.profile(active.profileId) : undefined)
  const showOrch = $derived(p.aiDock.mode === 'orchestrator')
  const showList = $derived(p.aiDock.mode === 'list' || (!showOrch && !active))

  function newAgentMenu(e: MouseEvent) {
    const installed = app.agents.filter((a) => app.detected[a.id]?.path)
    const items: MenuItem[] = installed.map((a) => ({
      label: a.name,
      color: a.color,
      run: () => void p.create(a.id),
    }))
    if (!items.length) {
      items.push({ label: 'Gerenciar agentes…', run: () => (p.aiDock.mode = 'list') })
    } else {
      items.push({ separator: true }, { label: 'Todos os agentes e contas', run: () => (p.aiDock.mode = 'list') })
    }
    openMenu(e, items)
  }

  function selectSession(id: string) {
    p.aiDock.sessionId = id
    p.aiDock.mode = 'session'
  }

  function popOut(id: string) {
    p.show({ kind: 'session', id }, true)
  }
</script>

<div class="dock">
  <div class="topbar">
    <div class="tabs grow" role="tablist" aria-label="Sessões de IA">
      {#each sessions as s (s.id)}
        {@const a = app.agent(s.agentId)}
        {@const isOn = !showList && !showOrch && active?.id === s.id}
        <div class="tab" class:on={isOn} role="presentation" onauxclick={(e) => e.button === 1 && p.remove(s.id)}>
          <button role="tab" aria-selected={isOn} class="tbtn" title="{s.title} ({a?.name ?? s.agentId})"
            onclick={() => selectSession(s.id)}>
            <StatusDot status={s.status} />
            <span class="ell">{s.title}</span>
          </button>
          <button class="ib x" aria-label="Fechar {s.title}" title="Encerrar e remover" onclick={() => p.remove(s.id)}>
            <Icon name="close" size={11} />
          </button>
        </div>
      {/each}
      {#if !sessions.length}
        <span class="kicker label">AGENTES IA</span>
      {/if}
    </div>
    <button class="ib" aria-label="Nova sessão de IA" title="Nova sessão de IA" onclick={newAgentMenu}>
      <Icon name="plus" size={15} />
    </button>
    <button class="ib" class:on={showOrch} aria-label="Orquestrador Multi-Agente" title="Orquestrador (disparar e gerenciar agentes)"
      onclick={() => (p.aiDock.mode = showOrch && active ? 'session' : 'orchestrator')}>
      <Icon name="server" size={14} />
    </button>
    <button class="ib" class:on={showList} aria-label="Lista de agentes e contas" title="Agentes e contas"
      onclick={() => (p.aiDock.mode = showList && active ? 'session' : 'list')}>
      <Icon name="agents" size={15} />
    </button>
    <button class="ib" aria-label="Recolher painel de IA" title="Recolher painel de IA (Ctrl+Shift+A)"
      onclick={() => (p.aiDock.open = false)}>
      <Icon name="close" size={14} />
    </button>
  </div>

  {#if showOrch}
    <div class="list-wrap">
      <OrchestratorView {p} />
    </div>
  {:else if showList}
    <div class="list-wrap">
      <AgentsPanel {p} />
    </div>
  {:else if active}
    <div class="subbar">
      <StatusDot status={active.status} />
      <span class="ell title">{active.title}</span>
      {#if activeAgent && activeProfile && app.multiAccount(activeAgent)}
        <span class="badge ell" style:--c={activeProfile.color}>{activeProfile.name}</span>
      {/if}
      <span class="grow"></span>
      {#if activeAgent?.chat}
        <button class="ib" aria-label={active.chat ? 'Abrir no terminal' : 'Abrir como chat'}
          title={active.chat ? 'Trocar para terminal' : 'Trocar para chat'}
          onclick={() => p.setChat(active, !active.chat)}>
          <Icon name={active.chat ? 'terminal' : 'chat'} size={14} />
        </button>
      {/if}
      <button class="ib" aria-label="Abrir no painel central" title="Abrir também no centro (dividir tela)"
        onclick={() => popOut(active.id)}>
        <Icon name="split" size={14} />
      </button>
      {#if p.running(active)}
        <button class="ib" aria-label="Parar {active.title}" title="Parar agente"
          onclick={() => attempt(api.stopSession(active.id))}>
          <Icon name="stop" size={14} />
        </button>
      {/if}
    </div>
    <div class="body">
      {#key `${active.id}:${p.runs[active.id] ?? 0}:${active.chat}`}
        {#if active.chat}
          <ChatView {p} s={active} focused />
        {:else}
          <TerminalView {p} s={active} focused />
        {/if}
      {/key}
    </div>
  {/if}
</div>

<style>
  .dock { flex: 1; min-height: 0; display: flex; flex-direction: column; background: var(--bg); }
  .topbar {
    display: flex; align-items: center; gap: 2px; height: 38px; flex: none;
    padding: 0 6px 0 8px; background: var(--surface-1); border-bottom: 1px solid var(--border);
  }
  .tabs { display: flex; align-items: center; gap: 3px; height: 100%; overflow-x: auto; scrollbar-width: none; }
  .label { padding-left: 4px; }
  .tab {
    display: flex; align-items: center; height: 28px; max-width: 150px; flex: none; padding-right: 3px;
    border-radius: 6px; border: 1px solid transparent; color: var(--text-3);
    transition: background-color 120ms ease, color 120ms ease, border-color 120ms ease;
  }
  .tab:hover { background: var(--surface-2); color: var(--text-2); }
  .tab.on {
    background: var(--blood-900);
    border-color: color-mix(in srgb, var(--blood-500) 55%, transparent);
    color: var(--text);
  }
  .tbtn { display: flex; align-items: center; gap: 6px; height: 100%; padding: 0 4px 0 8px; min-width: 0; font-size: 12px; font-weight: 500; }
  .x { width: 18px; height: 18px; }
  .tab:not(.on):not(:hover) .x { opacity: 0; }
  .subbar {
    display: flex; align-items: center; gap: 7px; height: 34px; flex: none;
    padding: 0 6px 0 12px; background: var(--surface-1); border-bottom: 1px solid var(--border);
  }
  .title { font-size: 12.5px; font-weight: 600; letter-spacing: -0.01em; }
  .list-wrap { flex: 1; min-height: 0; display: flex; flex-direction: column; background: var(--surface-1); }
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
</style>
