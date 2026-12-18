<script lang="ts">
  import { onMount } from 'svelte'
  import { openUrl } from '@tauri-apps/plugin-opener'
  import { app, type Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import { gh } from '../stores/github.svelte'
  import type { Device, LogLine, ProcessInfo } from '../stores/types'
  import { poll } from '../stores/timing'
  import { attempt, confirm, ui } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'

  let { p, url, onclose }: { p: Project; url: string; onclose: () => void } = $props()
  const id = $derived(p.ws.id)
  const b = $derived(p.browser)

  // --- endereço ---

  // svelte-ignore state_referenced_locally
  let input = $state(url)
  let typing = $state(false)
  $effect(() => {
    if (b && !typing) input = b.url === 'about:blank' ? '' : b.url
  })
  function go(e: SubmitEvent) {
    e.preventDefault()
    typing = false
    ;(document.activeElement as HTMLElement | null)?.blur()
    if (input.trim()) p.openPreview(input.trim())
  }

  // --- aparelho ---

  const devices: { name: string; d: Device }[] = [
    { name: 'Ajustar ao painel', d: { width: 0, height: 0, dpr: 0, mobile: false } },
    { name: 'Celular', d: { width: 390, height: 844, dpr: 3, mobile: true } },
    { name: 'Celular pequeno', d: { width: 360, height: 640, dpr: 3, mobile: true } },
    { name: 'Tablet', d: { width: 820, height: 1180, dpr: 2, mobile: true } },
    { name: 'Notebook', d: { width: 1366, height: 768, dpr: 1, mobile: false } },
    { name: 'Desktop', d: { width: 1920, height: 1080, dpr: 1, mobile: false } },
  ]
  const device = $derived(b?.device ?? devices[0].d)
  /** Posição na lista; girado conta como o mesmo aparelho. */
  const chosen = $derived(
    devices.findIndex(({ d }) => (d.width === device.width && d.height === device.height) || (d.width === device.height && d.height === device.width)),
  )
  const setDevice = (d: Device) => attempt(api.browser.device(id, d))
  function pick(e: Event) {
    const i = Number((e.currentTarget as HTMLSelectElement).value)
    if (devices[i]) void setDevice(devices[i].d)
  }
  function resize(e: Event, side: 'width' | 'height') {
    const n = Math.round(Number((e.currentTarget as HTMLInputElement).value))
    if (n >= 240 && n <= 4000) void setDevice({ ...device, [side]: n })
    else (e.currentTarget as HTMLInputElement).value = String(device[side])
  }

  // --- lugar da página na tela ---
  // A página é uma janela do Windows por cima desta: aqui só se calcula onde ela fica.

  let stage = $state<HTMLDivElement>()
  let box = $state({ x: 0, y: 0, width: 0, height: 0 })
  let dpr = $state(devicePixelRatio)
  function measure() {
    if (!stage) return
    const r = stage.getBoundingClientRect()
    if (r.x !== box.x || r.y !== box.y || r.width !== box.width || r.height !== box.height) {
      box = { x: r.x, y: r.y, width: r.width, height: r.height }
    }
    dpr = devicePixelRatio
  }
  onMount(() => {
    measure()
    const seen = new ResizeObserver(measure)
    seen.observe(stage!)
    // O painel também muda de lugar sem mudar de tamanho.
    const timer = setInterval(measure, 400)
    return () => {
      seen.disconnect()
      clearInterval(timer)
      void api.browser.place(id, null, 1).catch(() => {})
    }
  })
  const fit = $derived.by(() => {
    if (!device.width) return { x: 0, y: 0, width: box.width, height: box.height, scale: 1 }
    const gap = 10
    const scale = Math.max(0.1, Math.min(1, (box.width - gap * 2) / device.width, (box.height - gap * 2) / device.height))
    const width = device.width * scale
    const height = device.height * scale
    return { x: Math.max(0, (box.width - width) / 2), y: Math.max(0, (box.height - height) / 2), width, height, scale }
  })

  // Nada da interface consegue ficar por cima da página: com um diálogo, menu ou aviso aberto, entra uma foto dela.
  const toastOver = $derived(
    ui.toasts.length > 0 &&
      box.x + box.width > innerWidth - Math.min(400, innerWidth * 0.8) - 14 &&
      box.y + box.height > innerHeight - 14 - ui.toasts.length * 70,
  )
  const covered = $derived(
    ui.dialogs.length > 0 || !!ui.menu || !!ui.agentDialog || !!gh.modal || !!app.palette ||
      app.updatesDialog || app.settingsDialog || app.remoteDialog || toastOver,
  )
  let photo = $state('')
  const open = $derived(!!b)
  $effect(() => {
    if (!open) return
    if (covered) {
      let gone = false
      void api.browser.place(id, null, 1)
        .then(() => api.browser.picture(id))
        .then((data) => !gone && (photo = `data:image/jpeg;base64,${data}`))
        .catch(() => {})
      return () => {
        gone = true
        photo = ''
      }
    }
    if (box.width < 20 || box.height < 20) return
    const px = (n: number) => Math.round(n * dpr)
    const rect = { x: px(box.x + fit.x), y: px(box.y + fit.y), width: px(fit.width), height: px(fit.height) }
    void api.browser.place(id, rect, fit.scale).catch(() => {})
  })

  // --- quem está usando ---

  let agent = $state('')
  $effect(() => {
    if (b?.agent) {
      agent = b.agent
      return
    }
    // Entre uma ação e outra do agente há pausas: o aviso não fica piscando.
    const timer = setTimeout(() => (agent = ''), 4000)
    return () => clearTimeout(timer)
  })

  // --- servidores rodando ---

  let ports = $state<ProcessInfo[]>([])
  $effect(() => {
    const refresh = () => api.listProcesses(id).then((l) => (ports = l.filter((x) => x.port))).catch(() => {})
    void refresh()
    return poll(refresh, 5000)
  })

  // --- registros ---

  let drawer = $state(false)
  let kind = $state<'all' | 'bad' | 'console' | 'network'>('all')
  let logs = $state<LogLine[]>([])
  let list = $state<HTMLDivElement>()
  const shown = $derived(
    logs.filter((l) => (kind === 'bad' ? l.bad : kind === 'network' ? l.kind === 'network' : kind === 'console' ? l.kind !== 'network' : true)),
  )
  $effect(() => {
    if (!drawer || !open) return
    const read = () =>
      api.browser.logs(id).then((l) => {
        if (l.length !== logs.length || l.at(-1)?.at !== logs.at(-1)?.at) logs = l
      }).catch(() => {})
    void read()
    // Sem `poll`: usando a página, o foco está nela e não nesta janela.
    const timer = setInterval(() => !document.hidden && void read(), 700)
    return () => clearInterval(timer)
  })
  $effect(() => {
    void shown.length
    if (list) list.scrollTop = list.scrollHeight
  })
  async function clear() {
    await attempt(api.browser.clearLogs(id))
    logs = []
  }
  const time = (ms: number) => new Date(ms).toLocaleTimeString('pt-BR')

  async function forget() {
    const ok = await confirm(
      'Apagar os dados do navegador?',
      'Os logins, cookies e tudo o que os sites guardaram no navegador deste projeto serão apagados. Seu navegador do dia a dia não muda.',
      'Apagar dados',
      true,
    )
    if (!ok) return
    const back = b?.url
    if ((await attempt(api.browser.forget(id).then(() => true))) !== true) return
    p.browser = null
    if (back) p.openPreview(back)
  }
</script>

<div class="bar">
  <button class="ib" title="Voltar" aria-label="Voltar" disabled={!open} onclick={() => void api.browser.go(id, 'back').catch(() => {})}><Icon name="back" size={14} /></button>
  <button class="ib" title="Avançar" aria-label="Avançar" disabled={!open} onclick={() => void api.browser.go(id, 'forward').catch(() => {})}><Icon name="chevron" size={14} /></button>
  <button class="ib" class:spin={b?.loading} title="Recarregar" aria-label="Recarregar página" disabled={!open} onclick={() => attempt(api.browser.go(id, 'reload'))}><Icon name="refresh" size={14} /></button>
  <form class="addr grow" onsubmit={go}>
    <input class="field url" bind:value={input} onfocus={() => (typing = true)} onblur={() => (typing = false)}
      placeholder="localhost:5173 ou um site" aria-label="Endereço da página" spellcheck="false" />
  </form>
  <button class="ib" title="Ferramentas do desenvolvedor" aria-label="Ferramentas do desenvolvedor" disabled={!open} onclick={() => attempt(api.browser.devtools(id))}><Icon name="code" size={14} /></button>
  <button class="ib" title="Abrir no seu navegador" aria-label="Abrir no seu navegador" disabled={!b?.url.startsWith('http')} onclick={() => attempt(openUrl(b!.url))}><Icon name="globe" size={14} /></button>
  <button class="ib" title="Apagar logins e cookies deste navegador" aria-label="Apagar dados do navegador" disabled={!open} onclick={forget}><Icon name="trash" size={14} /></button>
  <button class="ib" title="Fechar navegador" aria-label="Fechar navegador" onclick={onclose}><Icon name="close" size={14} /></button>
</div>

<div class="bar second">
  <select class="field dev" aria-label="Tamanho da tela" disabled={!open} value={String(chosen)} onchange={pick}>
    {#each devices as { name, d }, i}<option value={String(i)}>{name}{d.width ? ` ${d.width}×${d.height}` : ''}</option>{/each}
    {#if chosen < 0}<option value="-1">Personalizado</option>{/if}
  </select>
  {#if device.width}
    <input class="field num tnum" type="number" min="240" max="4000" aria-label="Largura" value={device.width} onchange={(e) => resize(e, 'width')} />
    <span class="muted">×</span>
    <input class="field num tnum" type="number" min="240" max="4000" aria-label="Altura" value={device.height} onchange={(e) => resize(e, 'height')} />
    <button class="ib" title="Girar a tela" aria-label="Girar a tela" onclick={() => setDevice({ ...device, width: device.height, height: device.width })}><Icon name="rotate" size={14} /></button>
    <span class="muted tnum scale" title="Reduzido para caber no painel; a página continua vendo o tamanho real">{Math.round(fit.scale * 100)}%</span>
  {/if}
  {#if agent}<span class="agent" title="{agent} está usando o navegador"><span class="ldot live"></span><span class="ell">{agent} usando</span></span>{/if}
  <span class="grow"></span>
  {#each ports.slice(0, 4) as pr (pr.pid + ':' + pr.port)}
    {@const target = `http://localhost:${pr.port}`}
    <button class="port tnum" class:on={b?.url.startsWith(target)} title="Abrir {pr.name} na porta {pr.port}" onclick={() => p.openPreview(target)}>:{pr.port}</button>
  {/each}
  <button class="log-btn" class:on={drawer} aria-pressed={drawer} disabled={!open} title="Console, erros e rede da página" onclick={() => (drawer = !drawer)}>
    Registros{#if b?.errors}<span class="count tnum">{b.errors}</span>{/if}
  </button>
</div>

<div class="stage" bind:this={stage}>
  {#if !open}
    <div class="start">
      <Icon name="globe" size={26} />
      <p>Digite um endereço acima ou escolha um servidor em execução. Os agentes também podem abrir e testar páginas aqui.</p>
      {#if url}<button class="btn" onclick={() => p.openPreview(url)}>Abrir {url}</button>{/if}
    </div>
  {:else}
    <div class="hole" class:framed={device.width > 0} style:left="{fit.x}px" style:top="{fit.y}px" style:width="{fit.width}px" style:height="{fit.height}px">
      {#if photo}<img src={photo} alt="" />{/if}
    </div>
  {/if}
</div>

{#if drawer && open}
  <div class="drawer">
    <div class="tabs">
      {#each [['all', 'Tudo'], ['bad', 'Erros'], ['console', 'Console'], ['network', 'Rede']] as const as [k, label]}
        <button class:on={kind === k} onclick={() => (kind = k)}>{label}</button>
      {/each}
      <span class="grow"></span>
      <button onclick={clear}>Limpar</button>
      <button class="ib" aria-label="Fechar registros" onclick={() => (drawer = false)}><Icon name="close" size={12} /></button>
    </div>
    <div class="lines" bind:this={list}>
      {#each shown as l}
        <div class="line" class:bad={l.bad} class:warn={l.kind === 'warn'}><time>{time(l.at)}</time><span>{l.text}</span></div>
      {:else}
        <p class="empty">Nada registrado.</p>
      {/each}
    </div>
  </div>
{/if}

<style>
  .bar { display: flex; align-items: center; gap: 4px; height: 38px; flex: none; padding: 0 8px; background: var(--surface-1); }
  .second { height: 32px; gap: 6px; border-bottom: 1px solid var(--border); overflow: hidden; }
  .addr { display: flex; min-width: 0; }
  .url { height: 26px; padding: 2px 8px; font-family: var(--font-mono); font-size: 12px; }
  .spin :global(svg) { animation: spin 900ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spin :global(svg) { animation: none; } }
  .dev { width: auto; height: 24px; padding: 0 6px; font-size: 12px; flex: none; }
  .num { width: 58px; height: 24px; padding: 0 4px; font-size: 12px; flex: none; }
  .scale { font-size: 11px; flex: none; }
  .agent { min-width: 0; display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--blood-400); }
  .ldot { width: 6px; height: 6px; border-radius: 50%; background: var(--blood-500); flex: none; }
  .port, .log-btn {
    padding: 2px 8px; border-radius: 999px; border: 1px solid var(--border-strong); background: var(--surface-2);
    font-size: 11px; color: var(--text-2); white-space: nowrap; flex: none;
  }
  .port:hover, .log-btn:hover:not(:disabled) { color: var(--text); border-color: var(--blood-500); }
  .port.on, .log-btn.on { border-color: var(--blood-500); background: var(--blood-900); color: var(--text); }
  .log-btn:disabled { opacity: 0.5; }
  .count { margin-left: 5px; padding: 0 5px; border-radius: 999px; background: var(--down); color: #fff; font-weight: 600; }
  .stage { flex: 1; min-height: 0; position: relative; overflow: hidden; background: var(--bg); }
  .hole { position: absolute; }
  .hole.framed { outline: 1px solid var(--border-strong); }
  .hole img { width: 100%; height: 100%; display: block; }
  .start { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; padding: 24px; text-align: center; color: var(--text-3); }
  .start p { max-width: 340px; color: var(--text-2); }
  .drawer { height: 190px; flex: none; display: flex; flex-direction: column; border-top: 1px solid var(--border-strong); background: var(--surface-1); }
  .tabs { display: flex; align-items: center; gap: 2px; height: 28px; flex: none; padding: 0 6px; border-bottom: 1px solid var(--border); }
  .tabs button:not(.ib) { height: 100%; padding: 0 9px; font-size: 12px; color: var(--text-3); }
  .tabs button:not(.ib):hover { color: var(--text); }
  .tabs button.on { color: var(--text); box-shadow: inset 0 -2px 0 var(--blood-500); }
  .lines { flex: 1; min-height: 0; overflow: auto; user-select: text; font: 11.5px/1.5 var(--font-mono); }
  .line { display: flex; gap: 10px; padding: 2px 10px; border-bottom: 1px solid var(--border); color: var(--text-2); }
  .line span { white-space: pre-wrap; overflow-wrap: anywhere; min-width: 0; }
  .line time { color: var(--text-3); flex: none; }
  .line.warn { color: var(--warn); }
  .line.bad { color: var(--down); background: var(--down-bg); }
</style>
