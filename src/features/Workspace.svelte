<script lang="ts">
  import { app, type Project, type View } from '../stores/app.svelte'
  import Icon, { type IconName } from '../ui/Icon.svelte'
  import AgentsPanel from './AgentsPanel.svelte'
  import FilesPanel from './FilesPanel.svelte'
  import SearchPanel from './SearchPanel.svelte'
  import GitPanel from './GitPanel.svelte'
  import HistoryPanel from './HistoryPanel.svelte'
  import Panes from './Panes.svelte'
  import BottomPanel from './BottomPanel.svelte'

  let { p }: { p: Project } = $props()

  const views: { id: View; icon: IconName; label: string }[] = [
    { id: 'agents', icon: 'agents', label: 'Agentes (Ctrl+Shift+A)' },
    { id: 'files', icon: 'files', label: 'Arquivos (Ctrl+Shift+E)' },
    { id: 'search', icon: 'search', label: 'Buscar (Ctrl+Shift+F)' },
    { id: 'git', icon: 'git', label: 'Source control (Ctrl+Shift+G)' },
    { id: 'history', icon: 'history', label: 'Histórico (Ctrl+Shift+H)' },
  ]

  let width = $state(Number(localStorage.getItem('side') ?? 290))
  let height = $state(Number(localStorage.getItem('bottom') ?? 240))

  function drag(e: PointerEvent, move: (e: PointerEvent) => void) {
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    el.onpointermove = move
    el.onpointerup = () => {
      el.onpointermove = null
      localStorage.setItem('side', String(width))
      localStorage.setItem('bottom', String(height))
    }
  }

  // Arquivos abertos acompanham o disco só enquanto a aba está visível.
  $effect(() => {
    void p.syncDisk()
    const t = setInterval(() => void p.syncDisk(), 2000)
    return () => clearInterval(t)
  })
</script>

<div class="ws">
  <nav aria-label="Painéis">
    {#each views as v}
      <button class:on={p.view === v.id} aria-label={v.label} title={v.label} aria-pressed={p.view === v.id}
        onclick={() => (p.view = v.id)}><Icon name={v.icon} size={20} /></button>
    {/each}
    <span class="grow"></span>
    <button class:on={p.bottom.open && p.bottom.tab === 'bus'} aria-label="Conversas entre agentes" title="Conversas entre agentes"
      onclick={() => (p.bottom = { ...p.bottom, open: !(p.bottom.open && p.bottom.tab === 'bus'), tab: 'bus' })}>
      <Icon name="chat" size={20} />
    </button>
    <button class:on={p.bottom.open && p.bottom.tab === 'terminal'} aria-label="Terminal (Ctrl+')" title="Terminal (Ctrl+')"
      onclick={() => p.toggleTerminal()}><Icon name="terminal" size={20} /></button>
  </nav>
  <aside style:width="{width}px">
    {#if p.view === 'agents'}<AgentsPanel {p} />
    {:else if p.view === 'files'}<FilesPanel {p} />
    {:else if p.view === 'search'}<SearchPanel {p} />
    {:else if p.view === 'git'}<GitPanel {p} />
    {:else}<HistoryPanel {p} />{/if}
  </aside>
  <div class="vsplit" role="separator" aria-orientation="vertical"
    onpointerdown={(e) => drag(e, (m) => (width = Math.max(200, Math.min(innerWidth * 0.5, m.clientX - 46))))}></div>
  <section>
    <Panes {p} />
    {#if p.bottom.open}
      <div class="hsplit" role="separator" aria-orientation="horizontal"
        onpointerdown={(e) => drag(e, (m) => (height = Math.max(110, Math.min(innerHeight * 0.7, innerHeight - m.clientY))))}></div>
      <div class="bottom" style:height="{height}px"><BottomPanel {p} /></div>
    {/if}
  </section>
</div>

<style>
  .ws { flex: 1; display: flex; min-height: 0; }
  nav { width: 46px; flex: none; display: flex; flex-direction: column; background: var(--panel); border-right: 1px solid var(--line); }
  nav button { height: 44px; display: grid; place-items: center; color: #7a838d; }
  nav button:hover { color: var(--text); }
  nav button.on { color: var(--text); box-shadow: inset 2px 0 var(--accent); }
  aside { flex: none; display: flex; flex-direction: column; min-height: 0; background: var(--panel); }
  section { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .vsplit { width: 4px; margin: 0 -2px 0 -1px; z-index: 5; cursor: col-resize; flex: none; border-left: 1px solid var(--line); }
  .hsplit { height: 4px; cursor: row-resize; flex: none; border-top: 1px solid var(--line); }
  .vsplit:hover, .hsplit:hover { background: var(--accent); }
  .bottom { flex: none; min-height: 0; display: flex; flex-direction: column; }
</style>