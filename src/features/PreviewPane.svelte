<script lang="ts">
  import { openUrl } from '@tauri-apps/plugin-opener'
  import type { Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import type { ProcessInfo } from '../stores/types'
  import Icon from '../ui/Icon.svelte'

  let { p, url, onurl, onclose }: { p: Project; url: string; onurl: (next: string) => void; onclose: () => void } = $props()

  // svelte-ignore state_referenced_locally
  let input = $state(url)
  let nonce = $state(0)
  let autoReload = $state(true)
  let viewport = $state<'full' | 'tablet' | 'mobile'>('full')
  let ports = $state<ProcessInfo[]>([])
  let lastMtimeSig = ''

  $effect(() => {
    input = url
  })

  function go(e?: SubmitEvent) {
    e?.preventDefault()
    let next = input.trim()
    if (!next) return
    if (!/^https?:\/\//i.test(next)) next = `http://${next}`
    onurl(next)
    nonce += 1
  }

  function reload() {
    nonce += 1
  }

  // Recarga automática quando arquivos abertos no projeto mudam no disco.
  $effect(() => {
    if (!autoReload) return
    const t = setInterval(async () => {
      const files = p.docs.filter((d) => d.kind === 'file').map((d) => d.path)
      if (files.length) {
        const times = await p.fs.stat(files).catch(() => null)
        if (times) {
          const sig = times.join(',')
          if (lastMtimeSig && sig !== lastMtimeSig) nonce += 1
          lastMtimeSig = sig
        }
      }
    }, 1800)
    return () => clearInterval(t)
  })

  // Detecta portas locais em execução para acesso rápido.
  $effect(() => {
    const refresh = () => void api.listProcesses(p.ws.id).then((l) => (ports = l.filter((x) => x.port))).catch(() => {})
    refresh()
    const t = setInterval(refresh, 5000)
    return () => clearInterval(t)
  })

  const frameSrc = $derived.by(() => {
    try {
      const u = new URL(url)
      if (nonce > 0) u.searchParams.set('_mgk', String(nonce))
      return u.toString()
    } catch {
      return url
    }
  })
</script>

<div class="bar">
  <span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>
  <form class="addr grow" onsubmit={go}>
    <input class="field url" bind:value={input} placeholder="http://localhost:5173" aria-label="Endereço do preview" />
  </form>
  <span class="live-badge"><span class="ldot live"></span>LIVE</span>
  <button class="ib" title="Recarregar" aria-label="Recarregar preview" onclick={reload}><Icon name="refresh" size={14} /></button>
  <button class="pill auto" class:ok={autoReload} title="Recarregar automaticamente ao alterar arquivos" onclick={() => (autoReload = !autoReload)}>
    {autoReload ? 'Auto ON' : 'Auto OFF'}
  </button>
  <div class="vp">
    <button class:on={viewport === 'full'} title="Desktop" onclick={() => (viewport = 'full')}>100%</button>
    <button class:on={viewport === 'tablet'} title="Tablet (768px)" onclick={() => (viewport = 'tablet')}>768</button>
    <button class:on={viewport === 'mobile'} title="Mobile (390px)" onclick={() => (viewport = 'mobile')}>390</button>
  </div>
  <button class="ib" title="Abrir no navegador externo" aria-label="Abrir no navegador" onclick={() => void openUrl(url)}>
    <Icon name="globe" size={14} />
  </button>
  <button class="ib" title="Fechar preview" aria-label="Fechar preview" onclick={onclose}><Icon name="close" size={14} /></button>
</div>

{#if ports.length}
  <div class="ports-strip">
    <span class="kicker">Portas ativas</span>
    {#each ports.slice(0, 6) as pr (pr.pid + ':' + pr.port)}
      {@const target = `http://localhost:${pr.port}`}
      <button class="port-chip tnum" class:on={url.startsWith(target)} onclick={() => { input = target; onurl(target); nonce += 1 }}>
        :{pr.port} <span class="muted">{pr.name.replace(/\.exe$/i, '')}</span>
      </button>
    {/each}
  </div>
{/if}

<div class="stage">
  <div class="frame-wrap {viewport}">
    {#key nonce}
      <iframe title="Preview integrado" src={frameSrc}></iframe>
    {/key}
  </div>
</div>

<style>
  .bar {
    display: flex; align-items: center; gap: 6px; height: 38px; flex: none;
    padding: 0 8px 0 12px; background: var(--surface-1); border-bottom: 1px solid var(--border);
  }
  .dots { display: inline-flex; gap: 5px; flex: none; margin-right: 2px; }
  .dots i { width: 8px; height: 8px; border-radius: 50%; background: var(--border-strong); display: block; }
  .live-badge {
    display: inline-flex; align-items: center; gap: 5px; padding: 2px 7px; border-radius: 999px; flex: none;
    font-family: var(--font-mono); font-size: 10px; font-weight: 600; letter-spacing: 0.08em;
    color: var(--blood-400); background: var(--blood-900); border: 1px solid color-mix(in srgb, var(--blood-500) 45%, transparent);
  }
  .ldot { width: 6px; height: 6px; border-radius: 50%; background: var(--blood-500); box-shadow: var(--glow-red); }
  .addr { display: flex; min-width: 0; }
  .url { height: 26px; padding: 2px 8px; font-family: var(--font-mono); font-size: 12px; }
  .auto { cursor: pointer; flex: none; }
  .vp { display: flex; border: 1px solid var(--border-strong); border-radius: 6px; overflow: hidden; flex: none; }
  .vp button { padding: 2px 6px; font-family: var(--font-mono); font-size: 10px; color: var(--text-3); background: var(--surface-2); }
  .vp button:hover { color: var(--text); }
  .vp button.on { background: var(--blood-900); color: var(--text); }
  .ports-strip {
    display: flex; align-items: center; gap: 6px; padding: 5px 12px; flex: none; overflow-x: auto;
    background: var(--surface-1); border-bottom: 1px solid var(--border);
  }
  .port-chip {
    padding: 2px 8px; border-radius: 999px; border: 1px solid var(--border-strong); background: var(--surface-2);
    font-size: 11px; color: var(--text-2); white-space: nowrap;
  }
  .port-chip:hover { color: var(--text); border-color: var(--blood-500); }
  .port-chip.on { border-color: var(--blood-500); background: var(--blood-900); color: var(--text); }
  .stage { flex: 1; min-height: 0; display: flex; justify-content: center; background: var(--bg); overflow: auto; }
  .frame-wrap { width: 100%; height: 100%; background: #ffffff; transition: width 180ms ease; }
  .frame-wrap.tablet { width: 768px; max-width: 100%; border-inline: 1px solid var(--border-strong); }
  .frame-wrap.mobile { width: 390px; max-width: 100%; border-inline: 1px solid var(--border-strong); }
  iframe { width: 100%; height: 100%; border: 0; display: block; background: #ffffff; }
</style>
