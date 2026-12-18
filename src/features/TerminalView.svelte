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
  import { api } from '../stores/api'
  import type { SessionInfo } from '../stores/types'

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
      fontFamily: "'Cascadia Mono', Consolas, monospace",
      fontSize: 13,
      scrollback: 5000,
      cursorBlink: true,
      allowProposedApi: false,
      windowsPty: { backend: 'conpty', buildNumber: 22621 },
      theme: {
        background: '#16181b', foreground: '#d9dde1', cursor: '#6fb3a8', selectionBackground: '#3d5a5688',
        black: '#23272c', red: '#e5736b', green: '#7fbf7a', yellow: '#e3b05b', blue: '#6ea3e0', magenta: '#b892dc',
        cyan: '#6fb3a8', white: '#d9dde1', brightBlack: '#7a838d', brightRed: '#f08d86', brightGreen: '#98d393',
        brightYellow: '#f0c579', brightBlue: '#8bb9ee', brightMagenta: '#cbaae9', brightCyan: '#8ccbc1', brightWhite: '#ffffff',
      },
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
  .over { display: flex; align-items: center; gap: 8px; padding: 10px 12px; background: var(--raised); border-top: 1px solid var(--line); }
  .over.solid { order: -1; border-top: 0; border-bottom: 1px solid var(--line); }
</style>