<script lang="ts">
  import { app, type Project, type View } from '../stores/app.svelte'
  import { poll } from '../stores/timing'
  import Icon, { type IconName } from '../ui/Icon.svelte'
  import AgentsPanel from './AgentsPanel.svelte'
  import FilesPanel from './FilesPanel.svelte'
  import SearchPanel from './SearchPanel.svelte'
  import VersionsPanel from './github/VersionsPanel.svelte'
  import ProjectBar from './github/ProjectBar.svelte'
  import HistoryPanel from './HistoryPanel.svelte'
  import PromptsPanel from './PromptsPanel.svelte'
  import CostsPanel from './CostsPanel.svelte'
  import MemoryPanel from './MemoryPanel.svelte'
  import SkillsPanel from './SkillsPanel.svelte'
  import AiDock from './AiDock.svelte'
  import Panes from './Panes.svelte'
  import BottomPanel from './BottomPanel.svelte'
  import StatusBar from '../ui/StatusBar.svelte'

  let { p }: { p: Project } = $props()

  const views: { id: View; icon: IconName; label: string }[] = [
    { id: 'files', icon: 'files', label: 'Arquivos (Ctrl+Shift+E)' },
    { id: 'search', icon: 'search', label: 'Buscar (Ctrl+Shift+F)' },
    { id: 'git', icon: 'git', label: 'Versões e GitHub (Ctrl+Shift+G)' },
    { id: 'history', icon: 'history', label: 'Histórico de conversas (Ctrl+Shift+H)' },
    { id: 'prompts', icon: 'book', label: 'Textos prontos e instruções (Ctrl+Shift+P)' },
    { id: 'memory', icon: 'brain', label: 'Memória compartilhada' },
    { id: 'skills', icon: 'spark', label: 'Habilidades dos agentes' },
    { id: 'costs', icon: 'gauge', label: 'Custos e Limites (Ctrl+Shift+C)' },
  ]

  let width = $state(Number(localStorage.getItem('side') ?? 260))
  let aiWidth = $state(Number(localStorage.getItem('aiDockWidth') ?? 430))
  let height = $state(Number(localStorage.getItem('bottom') ?? 240))

  function drag(e: PointerEvent, move: (e: PointerEvent) => void) {
    const el = e.currentTarget as HTMLElement
    el.setPointerCapture(e.pointerId)
    el.onpointermove = move
    el.onpointerup = () => {
      el.onpointermove = null
      localStorage.setItem('side', String(width))
      localStorage.setItem('aiDockWidth', String(aiWidth))
      localStorage.setItem('bottom', String(height))
    }
  }

  // Arquivos abertos acompanham o disco só enquanto a aba está visível.
  $effect(() => {
    void p.syncDisk()
    return poll(() => p.syncDisk(), 2000)
  })
</script>

<ProjectBar {p} />
<div class="ws">
  <nav aria-label="Painéis">
    {#each views as v}
      <button class:on={p.view === v.id} aria-label={v.label} title={v.label} aria-pressed={p.view === v.id}
        onclick={() => (p.view = v.id)}><Icon name={v.icon} size={20} /></button>
    {/each}
    <span class="grow"></span>
    <button class:on={p.panes.some((x) => x.kind === 'preview')} aria-label="Navegador integrado (Ctrl+Shift+B)" title="Navegador integrado (Ctrl+Shift+B)"
      onclick={() => p.openPreview()}>
      <Icon name="globe" size={19} />
    </button>
    <button class:on={p.bottom.open && p.bottom.tab === 'processes'} aria-label="Servidores locais" title="Servidores locais: programas rodando em portas deste computador"
      onclick={() => (p.bottom = { ...p.bottom, open: !(p.bottom.open && p.bottom.tab === 'processes'), tab: 'processes' })}>
      <Icon name="server" size={19} />
    </button>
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
    {:else if p.view === 'git'}<VersionsPanel {p} />
    {:else if p.view === 'prompts'}<PromptsPanel {p} />
    {:else if p.view === 'memory'}<MemoryPanel {p} />
    {:else if p.view === 'skills'}<SkillsPanel {p} />
    {:else if p.view === 'costs'}<CostsPanel {p} />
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
  {#if p.aiDock.open}
    <div class="vsplit" role="separator" aria-orientation="vertical"
      onpointerdown={(e) => drag(e, (m) => (aiWidth = Math.max(280, Math.min(innerWidth * 0.6, innerWidth - m.clientX))))}></div>
    <aside class="ai-dock" style:width="{aiWidth}px">
      <AiDock {p} />
    </aside>
  {/if}
</div>
<StatusBar {p} />

<style>
  .ws { flex: 1; display: flex; min-height: 0; }
  nav {
    width: 48px;
    flex: none;
    display: flex;
    flex-direction: column;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
  }
  nav button {
    height: 44px;
    display: grid;
    place-items: center;
    color: var(--text-3);
    transition: color 140ms ease, background-color 140ms ease;
  }
  nav button:hover { color: var(--text); background: var(--surface-2); }
  nav button.on {
    color: var(--text);
    background: var(--blood-900);
    box-shadow: inset 2px 0 0 var(--blood-500);
  }
  aside { flex: none; display: flex; flex-direction: column; min-height: 0; background: var(--surface-1); }
  aside.ai-dock { background: var(--bg); }
  section { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .vsplit { width: 4px; margin: 0 -2px 0 -1px; z-index: 5; cursor: col-resize; flex: none; border-left: 1px solid var(--border); transition: background-color 140ms ease; }
  .hsplit { height: 4px; cursor: row-resize; flex: none; border-top: 1px solid var(--border); transition: background-color 140ms ease; }
  .vsplit:hover, .hsplit:hover { background: var(--blood-500); }
  .bottom { flex: none; min-height: 0; display: flex; flex-direction: column; background: var(--bg); }
</style>