<script lang="ts">
  import { onMount } from 'svelte'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { app } from './stores/app.svelte'
  import { api } from './stores/api'
  import { confirm } from './stores/ui.svelte'
  import TabBar from './ui/TabBar.svelte'
  import Overlays from './ui/Overlays.svelte'
  import CommandPalette from './ui/CommandPalette.svelte'
  import Workspace from './features/Workspace.svelte'
  import AgentDialog from './features/AgentDialog.svelte'
  import UpdatesDialog from './features/UpdatesDialog.svelte'
  import SettingsDialog from './features/SettingsDialog.svelte'
  import RemoteDialog from './features/RemoteDialog.svelte'
  import Home from './features/github/Home.svelte'
  import Dialogs from './features/github/Dialogs.svelte'
  import { gh } from './stores/github.svelte'

  onMount(() => {
    void app.init()
    const win = getCurrentWindow()
    const closing = win.onCloseRequested(async (e) => {
      e.preventDefault()
      await saveAll()
      const agents = app.projects.flatMap((p) => p.agentSessions.filter((s) => p.running(s))).length
      const dirty = app.projects.flatMap((p) => p.dirty).length
      const downloads = gh.downloads.filter((d) => !d.path).length
      if (agents || dirty || downloads) {
        const parts = [
          downloads && 'o projeto que está sendo baixado será cancelado',
          agents && `${agents} ${agents === 1 ? 'agente será encerrado' : 'agentes serão encerrados'}`,
          dirty && `${dirty} ${dirty === 1 ? 'arquivo não salvo será perdido' : 'arquivos não salvos serão perdidos'}`,
        ].filter(Boolean)
        const ok = await confirm('Fechar o TurboCode?', `Ao fechar, ${parts.join(' e ')}.`, 'Fechar', true)
        if (!ok) return
      }
      await win.destroy()
    })
    const timer = setInterval(saveAll, 4000)
    return () => {
      clearInterval(timer)
      void closing.then((off) => off())
    }
  })

  const lastSaved = new Map<string, string>()
  async function saveAll() {
    for (const p of app.projects) {
      if (!p.loaded) continue
      const state = p.snapshot()
      if (lastSaved.get(p.ws.id) === state) continue
      lastSaved.set(p.ws.id, state)
      await api.saveUiState(p.ws.id, state).catch(() => {})
    }
  }

  const views = { E: 'files', F: 'search', G: 'git', H: 'history', P: 'prompts', C: 'costs' } as const

  function keys(e: KeyboardEvent) {
    const p = app.current
    let hit = true
    if (e.ctrlKey && e.key === 'Tab') app.cycle(e.shiftKey ? -1 : 1)
    else if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key >= '1' && e.key <= '9') {
      const t = app.projects[Number(e.key) - 1]
      if (t) void app.activate(t.ws.id)
    } else if (e.ctrlKey && e.shiftKey && e.code === 'KeyN') app.home = true
    else if (e.ctrlKey && !e.shiftKey && !e.altKey && e.code === 'KeyP' && !inTerminal(e)) app.palette = 'files'
    else if (e.ctrlKey && !e.shiftKey && !e.altKey && e.code === 'KeyK' && !inTerminal(e)) app.palette = 'commands'
    else if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key === ',' && !inTerminal(e)) app.settingsDialog = true
    else if (e.ctrlKey && e.shiftKey && e.code === 'KeyW' && p) void app.closeProject(p)
    else if (e.ctrlKey && (e.code === 'Backquote' || e.key === "'") && p) void p.toggleTerminal()
    else if (e.ctrlKey && e.shiftKey && e.code === 'KeyA' && p) p.aiDock.open = !p.aiDock.open
    else if (e.ctrlKey && e.shiftKey && e.code === 'KeyB' && p) p.openPreview()
    else if (e.ctrlKey && e.shiftKey && p && e.key.toUpperCase() in views) p.view = views[e.key.toUpperCase() as keyof typeof views]
    // Recarregar a página derrubaria a interface; os terminais tratam Ctrl+R por conta própria.
    else if (e.key === 'F5' || (e.ctrlKey && !e.shiftKey && 'rp'.includes(e.key.toLowerCase()) && !inTerminal(e))) hit = true
    else hit = false
    if (hit) {
      e.preventDefault()
      e.stopPropagation()
    }
  }
  const inTerminal = (e: Event) => !!(e.target as HTMLElement).closest?.('.xterm')
</script>

<svelte:window onkeydowncapture={keys} oncontextmenu={(e) => e.preventDefault()} />

<div class="app">
  <TabBar />
  {#if app.current?.loaded}
    <!-- Só a aba ativa existe na tela: terminais e editor das outras são descarregados. -->
    {#key app.activeId}
      <Workspace p={app.current} />
    {/key}
  {:else if app.ready && app.home}
    <Home />
  {/if}
</div>
<AgentDialog />
<UpdatesDialog />
<SettingsDialog />
<RemoteDialog />
<CommandPalette />
<Dialogs />
<Overlays />

<style>
  .app { display: flex; flex-direction: column; height: 100%; }
</style>