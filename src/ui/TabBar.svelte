<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { app, type Project } from '../stores/app.svelte'
  import { theme } from '../stores/theme.svelte'
  import Icon from './Icon.svelte'

  const win = getCurrentWindow()
  let dragging = $state<number | null>(null)
  let over = $state<number | null>(null)

  const status = (p: Project) => {
    const all = p.agentSessions.map((s) => s.status)
    return (['awaiting', 'error', 'working'] as const).find((s) => all.includes(s)) ?? ''
  }
  const labels = { awaiting: 'agente aguardando você', error: 'agente com erro', working: 'agente trabalhando', '': '' }

  function drop(i: number) {
    if (dragging !== null && dragging !== i) void app.reorder(dragging, i)
    dragging = over = null
  }
</script>

<header data-tauri-drag-region>
  <button class="brand" title="TurboCode" aria-label="TurboCode — Início" onclick={() => (app.home = true)}>
    <img src="/logo.png" alt="TurboCode" width="20" height="20" />
  </button>
  <div class="tabs" role="tablist">
    {#each app.projects as p, i (p.ws.id)}
      <div class="tab" class:active={p === app.current} class:over={over === i && dragging !== i} role="presentation"
        draggable="true" ondragstart={() => (dragging = i)} ondragend={() => (dragging = over = null)}
        ondragover={(e) => { e.preventDefault(); over = i }} ondrop={() => drop(i)}
        onauxclick={(e) => e.button === 1 && app.closeProject(p)}>
        <button role="tab" aria-selected={p === app.current} class="name" title={p.ws.path}
          onclick={() => app.activate(p.ws.id)}>
          {#if status(p)}<span class="dot {status(p)}" title={labels[status(p)]}></span>{/if}
          <span class="ell">{p.ws.name}</span>
        </button>
        <button class="ib x" aria-label="Fechar aba {p.ws.name}" onclick={() => app.closeProject(p)}>
          <Icon name="close" size={12} />
        </button>
      </div>
    {/each}
    {#if app.home}
      <div class="tab active">
        <button role="tab" aria-selected="true" class="name"><Icon name="home" size={14} /><span class="ell">Nova aba</span></button>
        {#if app.projects.length}
          <button class="ib x" aria-label="Fechar nova aba" onclick={() => (app.home = false)}><Icon name="close" size={12} /></button>
        {/if}
      </div>
    {/if}
    <button class="ib add" aria-label="Nova aba" title="Nova aba (Ctrl+Shift+N)" onclick={() => (app.home = true)}>
      <Icon name="plus" />
    </button>
  </div>
  <div class="drag" data-tauri-drag-region></div>
  <button class="win remote-btn" class:live-on={app.remoteRunning}
    aria-label="Acesso remoto"
    title={app.remoteRunning ? 'Acesso remoto ligado' : 'Acesso remoto: usar pelo celular'}
    onclick={() => (app.remoteDialog = true)}>
    <Icon name="wifi" size={14} />
    {#if app.remoteRunning}<span class="live-dot"></span>{/if}
  </button>
  <button class="win upd-btn" class:has-upd={app.updateCount > 0}
    aria-label="Atualizações do app e CLIs"
    title={app.updateCount > 0 ? `${app.updateCount} atualização(ões) disponível(is)` : `Atualizações (v${app.appVersion})`}
    onclick={() => (app.updatesDialog = true)}>
    <Icon name="download" size={14} />
    {#if app.updateCount > 0}<span class="upd-badge tnum">{app.updateCount}</span>{/if}
  </button>
  <button class="win theme-btn" aria-label={theme.dark ? 'Alternar para modo claro' : 'Alternar para modo escuro'}
    title={theme.dark ? 'Modo claro' : 'Modo escuro'} onclick={() => theme.toggle()}>
    <Icon name={theme.dark ? 'sun' : 'moon'} size={14} />
  </button>
  <button class="win" aria-label="Minimizar" onclick={() => win.minimize()}><Icon name="minus" size={14} /></button>
  <button class="win" aria-label="Maximizar" onclick={() => win.toggleMaximize()}><Icon name="max" size={13} /></button>
  <button class="win close" aria-label="Fechar" onclick={() => win.close()}><Icon name="close" size={14} /></button>
</header>

<style>
  header {
    display: flex;
    height: 40px;
    flex: none;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }
  .tabs { display: flex; align-items: flex-end; min-width: 0; padding-left: 4px; gap: 3px; }
  .brand {
    width: 38px; height: 100%; flex: none; display: grid; place-items: center;
    padding-left: 4px; opacity: 0.92; transition: opacity 140ms ease, transform 120ms ease;
  }
  .brand:hover { opacity: 1; }
  .brand img { border-radius: 5px; display: block; }
  .tab {
    display: flex;
    align-items: center;
    width: 192px;
    min-width: 64px;
    flex: 0 1 192px;
    height: 32px;
    border-radius: 8px 8px 0 0;
    border: 1px solid transparent;
    border-bottom: 0;
    color: var(--text-3);
    padding-right: 5px;
    transition: background-color 140ms ease, color 140ms ease, border-color 140ms ease;
  }
  .tab:hover { background: var(--surface-1); color: var(--text-2); }
  .tab.active {
    background: var(--surface-1);
    border-color: var(--border);
    color: var(--text);
    box-shadow: inset 0 2px 0 var(--blood-500);
  }
  .tab.over { box-shadow: inset 2px 0 var(--blood-500); }
  .name {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    height: 100%;
    padding-left: 11px;
    text-align: left;
    font-size: 12.5px;
    font-weight: 500;
  }
  .x { width: 20px; height: 20px; }
  .tab:not(.active):not(:hover) .x { opacity: 0; }
  .add { margin: 0 6px 4px; }
  .drag { flex: 1; min-width: 40px; }
  .win {
    width: 44px;
    display: grid;
    place-items: center;
    color: var(--text-3);
    flex: none;
    transition: background-color 140ms ease, color 140ms ease;
  }
  .win:hover { background: var(--surface-2); color: var(--text); }
  .theme-btn { width: 38px; border-right: 1px solid var(--border); }
  .remote-btn { width: 38px; position: relative; }
  .remote-btn.live-on { color: var(--ok); }
  .live-dot { position: absolute; top: 8px; right: 7px; width: 6px; height: 6px; border-radius: 50%; background: var(--ok); }
  .upd-btn { width: 38px; position: relative; }
  .upd-btn.has-upd { color: var(--blood-400); }
  .upd-badge {
    position: absolute; top: 6px; right: 5px; min-width: 14px; height: 14px; padding: 0 3px;
    border-radius: 999px; background: var(--blood-500); color: #ffffff;
    font-size: 9px; font-weight: 700; display: grid; place-items: center; line-height: 1;
  }
  .win.close:hover { background: var(--blood-500); color: #ffffff; }
</style>