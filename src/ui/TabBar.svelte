<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { app, type Project } from '../stores/app.svelte'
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
  <div class="tabs" role="tablist">
    {#each app.projects as p, i (p.ws.id)}
      <div class="tab" class:active={p.ws.id === app.activeId} class:over={over === i && dragging !== i} role="presentation"
        draggable="true" ondragstart={() => (dragging = i)} ondragend={() => (dragging = over = null)}
        ondragover={(e) => { e.preventDefault(); over = i }} ondrop={() => drop(i)}
        onauxclick={(e) => e.button === 1 && app.closeProject(p)}>
        <button role="tab" aria-selected={p.ws.id === app.activeId} class="name" title={p.ws.path}
          onclick={() => app.activate(p.ws.id)}>
          {#if status(p)}<span class="dot {status(p)}" title={labels[status(p)]}></span>{/if}
          <span class="ell">{p.ws.name}</span>
        </button>
        <button class="ib x" aria-label="Fechar aba {p.ws.name}" onclick={() => app.closeProject(p)}>
          <Icon name="close" size={12} />
        </button>
      </div>
    {/each}
    <button class="ib add" aria-label="Abrir pasta em nova aba" title="Abrir pasta (Ctrl+Shift+N)" onclick={() => app.addProject()}>
      <Icon name="plus" />
    </button>
  </div>
  <div class="drag" data-tauri-drag-region></div>
  <button class="win" aria-label="Minimizar" onclick={() => win.minimize()}><Icon name="minus" size={14} /></button>
  <button class="win" aria-label="Maximizar" onclick={() => win.toggleMaximize()}><Icon name="max" size={13} /></button>
  <button class="win close" aria-label="Fechar" onclick={() => win.close()}><Icon name="close" size={14} /></button>
</header>

<style>
  header { display: flex; height: 38px; flex: none; background: #111315; }
  .tabs { display: flex; align-items: flex-end; min-width: 0; padding-left: 8px; gap: 2px; }
  .tab {
    display: flex; align-items: center; width: 190px; min-width: 64px; flex: 0 1 190px; height: 32px;
    border-radius: 7px 7px 0 0; color: var(--muted); padding-right: 5px;
  }
  .tab:hover { background: var(--panel); }
  .tab.active { background: var(--panel); color: var(--text); }
  .tab.over { box-shadow: inset 2px 0 var(--accent); }
  .name { flex: 1; display: flex; align-items: center; gap: 7px; min-width: 0; height: 100%; padding-left: 12px; text-align: left; }
  .x { width: 20px; height: 20px; }
  .tab:not(.active):not(:hover) .x { opacity: 0; }
  .add { margin: 0 6px 4px; }
  .drag { flex: 1; min-width: 40px; }
  .win { width: 46px; display: grid; place-items: center; color: var(--muted); flex: none; }
  .win:hover { background: var(--hover); color: var(--text); }
  .win.close:hover { background: #c42b1c; color: #fff; }
</style>