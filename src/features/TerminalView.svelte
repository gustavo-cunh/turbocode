<script lang="ts" module>
  /** Execuções que já apareceram na tela; só nelas o que chega primeiro é repetição. */
  const seen = new Set<string>()
  /** Tamanho de uma célula; corrigido pelo primeiro terminal aberto. */
  let cell = { w: 7.62, h: 15 }
</script>

<script lang="ts">
  import { onMount } from 'svelte'
  import { Terminal } from '@xterm/xterm'
  import { FitAddon } from '@xterm/addon-fit'
  import { WebLinksAddon } from '@xterm/addon-web-links'
  import { openUrl } from '@tauri-apps/plugin-opener'
  import '@xterm/xterm/css/xterm.css'
  import { TERMINAL, type Project } from '../stores/app.svelte'
  import { theme } from '../stores/theme.svelte'
  import { api } from '../stores/api'
  import type { SessionInfo } from '../stores/types'

  const termTheme = (dark: boolean) =>
    dark
      ? {
          background: '#060608', foreground: '#ededf0', cursor: '#e11d2e', selectionBackground: '#e11d2e44',
          black: '#111116', red: '#f85149', green: '#3fb950', yellow: '#e3a008', blue: '#8e8ea0', magenta: '#ff3b4a',
          cyan: '#a1a1aa', white: '#ededf0', brightBlack: '#63636e', brightRed: '#ff6b6b', brightGreen: '#56d364',
          brightYellow: '#f2be42', brightBlue: '#b4b4c4', brightMagenta: '#ff6b78', brightCyan: '#d4d4dc', brightWhite: '#ffffff',
        }
      : {
          background: '#f6f6f7', foreground: '#0e0e12', cursor: '#c8102e', selectionBackground: '#c8102e30',
          black: '#0e0e12', red: '#dc2626', green: '#15803d', yellow: '#b45309', blue: '#52525b', magenta: '#c8102e',
          cyan: '#3f3f46', white: '#e7e7ec', brightBlack: '#6e6e78', brightRed: '#e11d2e', brightGreen: '#16a34a',
          brightYellow: '#d97706', brightBlue: '#71717a', brightMagenta: '#e11d2e', brightCyan: '#52525b', brightWhite: '#ffffff',
        }

  let { p, s, focused = false }: { p: Project; s: SessionInfo; focused?: boolean } = $props()
  let host: HTMLDivElement
  let term: Terminal | undefined = $state()
  const on = $derived(p.running(s))
  // A sessão pode ter acabado antes de este painel existir: não há processo a que se ligar.
  // svelte-ignore state_referenced_locally
  const startedRunning = p.running(s)

  onMount(() => {
    const id = s.id
    p.sizes[id] = {
      cols: Math.max(20, Math.floor((host.clientWidth - 24) / cell.w)),
      rows: Math.max(5, Math.floor((host.clientHeight - 6) / cell.h)),
    }
    if (!startedRunning) return
    const t = new Terminal({
      fontFamily: "'JetBrains Mono Variable', 'JetBrains Mono', ui-monospace, Consolas, monospace",
      fontSize: 13,
      scrollback: 5000,
      cursorBlink: true,
      allowProposedApi: false,
      windowsPty: { backend: 'conpty', buildNumber: 22621 },
      theme: termTheme(theme.dark),
    })
    const fit = new FitAddon()
    t.loadAddon(fit)
    t.loadAddon(new WebLinksAddon((_, url) => void openUrl(url)))
    t.open(host)

    const send = (data: string) => void api.sessionInput(id, data).catch(() => {})
    // Enquanto o histórico é redesenhado, as respostas automáticas do terminal não podem virar digitação.
    const run = `${id}:${p.runs[id] ?? 0}`
    let replaying = seen.has(run)
    seen.add(run)
    t.onData((d) => !replaying && send(d))
    t.attachCustomKeyEventHandler((e) => {
      if (e.type !== 'keydown') return true
      if (e.ctrlKey && e.key === 'Tab') return false
      if (e.ctrlKey && !e.altKey && e.code === 'KeyC' && (e.shiftKey || t.hasSelection())) {
        void navigator.clipboard.writeText(t.getSelection())
        t.clearSelection()
        e.preventDefault()
        return false
      }
      // O navegador cola e o xterm recebe pelo evento de colagem.
      if (e.ctrlKey && !e.altKey && e.code === 'KeyV') return false
      if (e.shiftKey && e.key === 'Enter' && s.agentId !== TERMINAL) {
        e.preventDefault()
        send('\x1b\r')
        return false
      }
      return true
    })

    let first = true
    const resize = () => {
      if (!host.clientWidth || !host.clientHeight) return
      fit.fit()
      p.sizes[id] = { cols: t.cols, rows: t.rows }
      const screen = host.querySelector('.xterm-screen')
      if (screen) cell = { w: screen.clientWidth / t.cols, h: screen.clientHeight / t.rows }
      void api.resizeSession(id, t.cols, t.rows).catch(() => {})
    }
    resize()
    void api
      .attachSession(id, (data) => {
        if (first) {
          first = false
          t.write(data, () => (replaying = false))
        } else t.write(data)
      })
      .catch(() => {})
    let frame = 0
    const ro = new ResizeObserver(() => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(resize)
    })
    ro.observe(host)
    term = t
    return () => {
      ro.disconnect()
      cancelAnimationFrame(frame)
      void api.detachSession(id)
      t.dispose()
    }
  })

  $effect(() => {
    if (focused) term?.focus()
  })
  $effect(() => {
    if (term) term.options.theme = termTheme(theme.dark)
  })
</script>

<div class="wrap">
  <div class="host" bind:this={host}></div>
  {#if !on}
    <div class="over" class:solid={!startedRunning} role="status">
      <span class="grow">{s.status === 'error' ? 'A sessão terminou com erro.' : 'Sessão encerrada.'}</span>
      <button class="btn" onclick={() => p.remove(s.id)}>Remover</button>
      {#if s.agentId !== TERMINAL}
        <button class="btn primary" onclick={() => p.start(s.id, 'resume')}>Retomar conversa</button>
      {:else}
        <button class="btn primary" onclick={() => p.start(s.id, 'new')}>Abrir de novo</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .wrap { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .host { flex: 1; min-height: 0; overflow: hidden; }
  /* O ajuste de tamanho desconta o espaçamento do .xterm, não o do pai. */
  .host :global(.xterm) { padding: 6px 0 0 10px; background: var(--bg); }
  .host :global(.xterm-viewport), .host :global(.xterm-scrollable-element) { background: var(--bg) !important; }
  .over { display: flex; align-items: center; gap: 8px; padding: 10px 12px; background: var(--surface-1); border-top: 1px solid var(--border); }
  .over.solid { order: -1; border-top: 0; border-bottom: 1px solid var(--border); }
</style>