<script lang="ts">
  import { app } from '../stores/app.svelte'
  import { settings } from '../stores/settings.svelte'
  import { theme } from '../stores/theme.svelte'
  import { toast } from '../stores/ui.svelte'
  import Icon from './Icon.svelte'

  interface Cmd {
    id: string
    label: string
    hint?: string
    run: () => void
  }

  let input = $state('')
  let files = $state<string[]>([])
  let loading = $state(false)
  let selected = $state(0)
  let box: HTMLInputElement | undefined = $state()

  const p = $derived(app.current)
  const isCmd = $derived(app.palette === 'commands' || input.startsWith('>'))
  const query = $derived((input.startsWith('>') ? input.slice(1) : input).trim().toLowerCase())

  $effect(() => {
    if (!app.palette) return
    input = app.palette === 'commands' ? '>' : ''
    selected = 0
    setTimeout(() => box?.focus(), 0)
    if (p) {
      loading = true
      void p.fs
        .listAllFiles()
        .then((l) => (files = l))
        .catch(() => (files = []))
        .finally(() => (loading = false))
    } else {
      files = []
    }
  })

  const gitMap = $derived.by(() => {
    const m = new Map<string, string>()
    for (const c of p?.git?.changes ?? []) m.set(c.path.replaceAll('\\', '/'), c.kind)
    return m
  })

  function fuzzyScore(text: string, q: string): number {
    if (!q) return 1
    const low = text.toLowerCase()
    const idx = low.indexOf(q)
    if (idx >= 0) return 1000 - idx - low.length * 0.1
    let ti = 0
    let score = 0
    for (const ch of q) {
      const f = low.indexOf(ch, ti)
      if (f < 0) return -1
      score += f === ti ? 10 : 2
      ti = f + 1
    }
    return score - low.length * 0.05
  }

  const fileMatches = $derived.by(() => {
    if (isCmd) return []
    return files
      .map((path) => ({ path, score: fuzzyScore(path, query) }))
      .filter((x) => x.score >= 0)
      .sort((a, b) => b.score - a.score)
      .slice(0, 40)
  })

  const commands = $derived.by((): Cmd[] => {
    const list: Cmd[] = [
      { id: 'settings', label: 'Abrir Configurações', hint: 'Ctrl+,', run: () => (app.settingsDialog = true) },
      { id: 'theme', label: `Alternar Tema (${theme.dark ? 'Claro' : 'Escuro'})`, run: () => theme.toggle() },
      { id: 'autosave', label: `Auto-Save: ${settings.autoSave ? 'Desativar' : 'Ativar'}`, run: () => settings.update('autoSave', !settings.autoSave) },
      { id: 'wrap', label: `Word Wrap: ${settings.wordWrap === 'on' ? 'Desativar' : 'Ativar'}`, run: () => settings.update('wordWrap', settings.wordWrap === 'on' ? 'off' : 'on') },
      { id: 'minimap', label: `Minimapa: ${settings.minimap ? 'Ocultar' : 'Mostrar'}`, run: () => settings.update('minimap', !settings.minimap) },
      { id: 'updates', label: 'Verificar Atualizações (App e CLIs)', run: () => (app.updatesDialog = true) },
      { id: 'remote', label: 'Abrir Acesso Remoto ADE (Web / Celular)', run: () => (app.remoteDialog = true) },
    ]
    if (p) {
      list.push(
        { id: 'memory', label: 'Abrir Memória Compartilhada Persistente', run: () => (p.view = 'memory') },
        { id: 'skills', label: 'Abrir Marketplace de Skills', run: () => (p.view = 'skills') },
        { id: 'saveall', label: 'Salvar todos os arquivos', run: () => { for (const d of p.dirty) void p.save(d); toast('Arquivos salvos.') } },
        { id: 'aidock', label: 'Alternar Painel de IAs (Direita)', hint: 'Ctrl+Shift+A', run: () => (p.aiDock.open = !p.aiDock.open) },
        { id: 'orch', label: 'Abrir Orquestrador Multi-Agente', run: () => { p.aiDock.open = true; p.aiDock.mode = 'orchestrator' } },
        { id: 'preview', label: 'Abrir Preview Integrado', hint: 'Ctrl+Shift+B', run: () => p.openPreview() },
        { id: 'term', label: 'Alternar Terminal', hint: "Ctrl+'", run: () => void p.toggleTerminal() },
        { id: 'procs', label: 'Abrir Gerenciador de Portas e Processos', run: () => (p.bottom = { ...p.bottom, open: true, tab: 'processes' }) },
        { id: 'prompts', label: 'Abrir Biblioteca de Prompts e Instruções', hint: 'Ctrl+Shift+P', run: () => (p.view = 'prompts') },
        { id: 'costs', label: 'Abrir Painel de Custos e Limites', hint: 'Ctrl+Shift+C', run: () => (p.view = 'costs') },
      )
      for (const a of app.agents.filter((x) => app.detected[x.id]?.path)) {
        list.push({ id: `spawn:${a.id}`, label: `Disparar agente: ${a.name}`, run: () => void p.create(a.id) })
      }
    }
    if (!query) return list
    return list.filter((c) => fuzzyScore(c.label, query) >= 0)
  })

  const total = $derived(isCmd ? commands.length : fileMatches.length)
  $effect(() => {
    void [query, isCmd]
    selected = 0
  })

  function close() {
    app.palette = null
  }

  function runSelected(index = selected) {
    if (isCmd) {
      const c = commands[index]
      if (!c) return
      close()
      c.run()
    } else {
      const f = fileMatches[index]
      if (!f || !p) return
      close()
      void p.openFile(f.path)
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault()
      close()
    } else if (e.key === 'ArrowDown') {
      e.preventDefault()
      if (total) selected = (selected + 1) % total
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      if (total) selected = (selected - 1 + total) % total
    } else if (e.key === 'Enter') {
      e.preventDefault()
      runSelected()
    }
  }
</script>

{#if app.palette}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="veil" onclick={close}>
    <div class="pal mgk-card mgk-ticks" role="dialog" tabindex="-1" aria-label="Paleta rápida" onclick={(e) => e.stopPropagation()}>
      <span class="mgk-tick-tr" aria-hidden="true"></span>
      <span class="mgk-tick-bl" aria-hidden="true"></span>
      <div class="in-row">
        <Icon name={isCmd ? 'terminal' : 'search'} size={15} />
        <input bind:this={box} bind:value={input} onkeydown={onKey}
          placeholder={isCmd ? 'Digite um comando...' : 'Buscar arquivo por nome (ou digite > para comandos)...'} />
        <span class="kicker">{isCmd ? 'COMANDOS' : 'ARQUIVOS'}</span>
      </div>
      <div class="results">
        {#if isCmd}
          {#each commands as c, i (c.id)}
            <button class="row-item" class:sel={i === selected} onmouseenter={() => (selected = i)} onclick={() => runSelected(i)}>
              <span class="grow ell">{c.label}</span>
              {#if c.hint}<kbd class="tnum">{c.hint}</kbd>{/if}
            </button>
          {:else}
            <p class="empty">Nenhum comando encontrado.</p>
          {/each}
        {:else if loading && !files.length}
          <p class="empty">Indexando arquivos do projeto…</p>
        {:else}
          {#each fileMatches as f, i (f.path)}
            {@const parts = f.path.split('/')}
            {@const name = parts.pop()}
            {@const dir = parts.join('/')}
            {@const st = gitMap.get(f.path)}
            <button class="row-item" class:sel={i === selected} onmouseenter={() => (selected = i)} onclick={() => runSelected(i)}>
              <span class="fname ell">{name}</span>
              {#if dir}<span class="dir ell grow">{dir}</span>{:else}<span class="grow"></span>{/if}
              {#if st === 'modified' || st === 'renamed'}<span class="gb mod tnum">M</span>
              {:else if st === 'new'}<span class="gb new tnum">U</span>{/if}
            </button>
          {:else}
            <p class="empty">{p ? 'Nenhum arquivo encontrado.' : 'Abra um projeto para buscar arquivos.'}</p>
          {/each}
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .veil {
    position: fixed; inset: 0; z-index: 80; background: var(--backdrop); backdrop-filter: blur(3px);
    display: flex; justify-content: center; align-items: flex-start; padding-top: 10vh;
  }
  .pal { width: min(620px, 92vw); overflow: hidden; box-shadow: var(--shadow-modal); border-color: var(--border-strong); }
  .in-row {
    display: flex; align-items: center; gap: 10px; padding: 11px 14px;
    border-bottom: 1px solid var(--border); background: var(--surface-2); color: var(--text-3);
  }
  .in-row input { flex: 1; border: 0; outline: 0; background: none; color: var(--text); font-size: 13.5px; }
  .in-row input::placeholder { color: var(--text-3); }
  .results { max-height: 52vh; overflow: auto; padding: 5px; }
  .row-item {
    display: flex; align-items: center; gap: 8px; width: 100%; padding: 7px 10px;
    border-radius: 6px; text-align: left; font-size: 13px; color: var(--text-2);
  }
  .row-item.sel { background: var(--blood-900); color: var(--text); box-shadow: inset 2px 0 0 var(--blood-500); }
  .fname { font-weight: 500; color: var(--text); flex: none; max-width: 55%; }
  .dir { font-family: var(--font-mono); font-size: 11.5px; color: var(--text-3); }
  kbd {
    padding: 1px 6px; border-radius: 5px; border: 1px solid var(--border-strong);
    background: var(--surface-2); font-size: 10.5px; color: var(--text-3);
  }
  .gb { font-size: 11px; font-weight: 700; }
  .gb.mod { color: var(--warn); }
  .gb.new { color: var(--ok); }
</style>
