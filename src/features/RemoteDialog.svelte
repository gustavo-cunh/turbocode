<script lang="ts">
  import { openUrl } from '@tauri-apps/plugin-opener'
  import { app } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import type { RemoteStatus } from '../stores/types'
  import { attempt, toast } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'

  let status = $state<RemoteStatus>({ running: false, port: 3777, token: '', url: '', lanUrl: null })
  let port = $state(3777)
  let lan = $state(false)
  let busy = $state(false)

  const close = () => (app.remoteDialog = false)
  const modal = (el: HTMLDialogElement) => el.showModal()

  $effect(() => {
    if (!app.remoteDialog) return
    void api.remoteStatus().then((s) => {
      status = s
      app.remoteRunning = s.running
      if (s.port) port = s.port
    })
  })

  async function start() {
    busy = true
    const r = await attempt(api.remoteStart(Number(port) || 3777, lan))
    if (r) {
      status = r
      app.remoteRunning = r.running
      toast('Acesso remoto ligado.')
    }
    busy = false
  }

  async function stop() {
    busy = true
    await attempt(api.remoteStop())
    status = { running: false, port, token: '', url: '', lanUrl: null }
    app.remoteRunning = false
    busy = false
    toast('Acesso remoto desligado.')
  }

  async function copy(text: string) {
    await navigator.clipboard.writeText(text)
    toast('Copiado para a área de transferência.')
  }
</script>

{#if app.remoteDialog}
  <dialog use:modal onclose={close} aria-label="Acesso remoto">
    <div class="top">
      <div class="grow">
        <div class="kicker">CELULAR OU OUTRO COMPUTADOR</div>
        <h2>Acesso remoto</h2>
      </div>
      <span class="pill {status.running ? 'ok' : ''}">{status.running ? 'Ligado' : 'Desligado'}</span>
      <button class="ib" aria-label="Fechar" onclick={close}><Icon name="close" /></button>
    </div>

    <p class="muted intro">
      Veja seus agentes, mande tarefas e pare-os pelo navegador do celular ou de outro computador. Funciona enquanto o TurboCode estiver aberto.
    </p>

    {#if !status.running}
      <div class="mgk-card cfg">
        <div class="row">
          <label class="grow">
            <span>Porta <span class="muted">(mude só se o TurboCode disser que está em uso)</span></span>
            <input class="field tnum" type="number" min="1024" max="65535" bind:value={port} />
          </label>
        </div>
        <label class="chk">
          <input type="checkbox" bind:checked={lan} /> Permitir pelo Wi-Fi (celular e outros computadores)
        </label>
        {#if lan}
          <p class="warn" role="note">
            Use só na rede da sua casa, nunca em Wi-Fi público. A conexão não é criptografada: alguém na mesma rede
            poderia copiar o código de acesso e comandar seus agentes, que leem e alteram seus arquivos.
          </p>
        {/if}
        <div class="row end">
          <button class="btn primary" disabled={busy} onclick={start}>
            <Icon name="wifi" size={14} /> Ligar acesso remoto
          </button>
        </div>
      </div>
    {:else}
      <div class="mgk-card mgk-ticks active-box">
        <span class="mgk-tick-tr" aria-hidden="true"></span>
        <span class="mgk-tick-bl" aria-hidden="true"></span>
        {#if status.lanUrl}
          <div class="kicker">LINK PARA O CELULAR OU OUTRO COMPUTADOR</div>
          <div class="row url-row">
            <code class="ell grow">{status.lanUrl}</code>
            <button class="btn tiny" onclick={() => copy(status.lanUrl!)}>Copiar</button>
          </div>
        {/if}
        <div class="kicker">LINK NESTE COMPUTADOR</div>
        <div class="row url-row">
          <code class="ell grow">{status.url}</code>
          <button class="btn tiny" onclick={() => copy(status.url)}>Copiar</button>
          <button class="btn tiny" onclick={() => void openUrl(status.url)}>Abrir</button>
        </div>
        <div class="kicker">CÓDIGO DE ACESSO (MUDA CADA VEZ QUE VOCÊ LIGA)</div>
        <div class="row url-row">
          <code class="grow">{status.token}</code>
          <button class="btn tiny" onclick={() => copy(status.token)}>Copiar</button>
        </div>
        <div class="row end">
          <button class="btn danger" disabled={busy} onclick={stop}>Desligar acesso remoto</button>
        </div>
      </div>
    {/if}
  </dialog>
{/if}

<style>
  dialog {
    width: min(560px, 94vw); max-height: 86vh; overflow: auto; padding: 20px 22px; color: var(--text);
    background: var(--surface-1); border: 1px solid var(--border-strong); border-radius: var(--radius-card);
    box-shadow: var(--shadow-modal);
  }
  dialog::backdrop { background: var(--backdrop); backdrop-filter: blur(4px); }
  .top { display: flex; align-items: flex-start; gap: 8px; margin-bottom: 10px; }
  h2 { font-size: 16px; font-weight: 600; letter-spacing: -0.02em; margin-top: 2px; }
  .intro { font-size: 12.5px; margin-bottom: 14px; }
  .cfg, .active-box { padding: 14px; display: grid; gap: 10px; }
  label { display: grid; gap: 4px; }
  .warn { margin: 0; padding: 8px 10px; border: 1px solid var(--warn); border-radius: 8px; line-height: 1.5; }
  .chk { display: flex; align-items: center; gap: 7px; font-size: 12.5px; color: var(--text-2); }
  .chk input { accent-color: var(--blood-500); }
  .url-row { padding: 6px 8px; border-radius: var(--radius-control); background: var(--code-bg); border: 1px solid var(--border); }
  code { font-family: var(--font-mono); font-size: 11.5px; user-select: text; color: var(--text); }
  .tiny { padding: 3px 8px; font-size: 11px; }
  .end { justify-content: flex-end; margin-top: 4px; }
</style>
