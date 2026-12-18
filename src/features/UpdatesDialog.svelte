<script lang="ts">
  import { app, TERMINAL } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import { attempt, toast } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'

  let installingApp = $state(false)
  let appStatus = $state('')

  const close = () => (app.updatesDialog = false)
  const modal = (el: HTMLDialogElement) => el.showModal()

  async function installAppUpdate() {
    installingApp = true
    appStatus = 'Verificando pacote de atualização…'
    try {
      const { check } = await import('@tauri-apps/plugin-updater')
      const upd = await check()
      if (!upd) {
        appStatus = 'Você já está na versão mais recente.'
        toast(appStatus)
        return
      }
      appStatus = `Baixando v${upd.version}…`
      await upd.downloadAndInstall()
      appStatus = 'Atualização instalada. Reinicie o app para concluir.'
      toast(appStatus)
    } catch (err) {
      appStatus = `Atualização automática não configurada neste build (${String(err)}).`
    } finally {
      installingApp = false
    }
  }

  async function runCliUpdate(cmd: string) {
    const w = app.current
    if (!w) return toast('Abra um projeto primeiro para executar a atualização no terminal.', true)
    close()
    const s = await w.create(TERMINAL, { shell: 'powershell' })
    if (!s) return
    setTimeout(() => void attempt(api.sessionInput(s.id, cmd)), 1200)
    toast('Comando de atualização enviado ao terminal. Aperte Enter para confirmar.')
  }
</script>

{#if app.updatesDialog}
  <dialog use:modal onclose={close} aria-label="Atualizações do app e CLIs">
    <div class="top">
      <div class="grow">
        <div class="kicker">CONTROLE DE VERSÕES</div>
        <h2>Atualizações</h2>
      </div>
      <button class="ib" aria-label="Verificar novamente" title="Verificar novamente" disabled={app.checkingUpdates} onclick={() => app.checkUpdates(false)}>
        <Icon name="refresh" size={15} />
      </button>
      <button class="ib" aria-label="Fechar" onclick={close}><Icon name="close" /></button>
    </div>

    <section class="mgk-card mgk-ticks block">
      <span class="mgk-tick-tr" aria-hidden="true"></span>
      <span class="mgk-tick-bl" aria-hidden="true"></span>
      <div class="row">
        <div class="grow">
          <div class="kicker">APLICATIVO</div>
          <strong>EditorProMax <span class="tnum muted">v{app.appVersion}</span></strong>
        </div>
        {#if app.appUpdateAvailable}
          <span class="pill warn tnum">v{app.appUpdateAvailable} disponível</span>
          <button class="btn primary" disabled={installingApp} onclick={installAppUpdate}>
            {installingApp ? 'Instalando…' : 'Atualizar app'}
          </button>
        {:else}
          <span class="pill ok">Atualizado</span>
          <button class="btn" disabled={installingApp} onclick={installAppUpdate}>Verificar</button>
        {/if}
      </div>
      {#if appStatus}<p class="muted status">{appStatus}</p>{/if}
    </section>

    <div class="kicker sec">CLIs de Agentes</div>
    <div class="mgk-card list">
      {#each app.cliUpdates as u (u.agentId)}
        <div class="cli-row">
          <div class="grow">
            <strong>{u.name}</strong>
            <div class="muted tnum ver">
              {#if !u.current}
                Não instalada
              {:else if u.latest}
                v{u.current} → v{u.latest}
              {:else}
                v{u.current}
              {/if}
            </div>
          </div>
          {#if u.hasUpdate}
            <span class="pill warn">Nova versão</span>
            {#if u.updateCommand}
              <button class="btn primary tiny" onclick={() => runCliUpdate(u.updateCommand!)}>Atualizar</button>
            {/if}
          {:else if u.current}
            <span class="pill ok">Em dia</span>
          {:else}
            <span class="pill">Ausente</span>
          {/if}
        </div>
      {:else}
        <p class="empty">{app.checkingUpdates ? 'Consultando versões das CLIs…' : 'Nenhuma CLI verificada ainda.'}</p>
      {/each}
    </div>
  </dialog>
{/if}

<style>
  dialog {
    width: min(560px, 94vw); max-height: 86vh; overflow: auto; padding: 20px 22px; color: var(--text);
    background: var(--surface-1); border: 1px solid var(--border-strong); border-radius: var(--radius-card);
    box-shadow: var(--shadow-modal);
  }
  dialog::backdrop { background: var(--backdrop); backdrop-filter: blur(4px); }
  .top { display: flex; align-items: flex-start; gap: 6px; margin-bottom: 14px; }
  h2 { font-size: 16px; font-weight: 600; letter-spacing: -0.02em; margin-top: 2px; }
  .block { padding: 12px 14px; display: grid; gap: 8px; }
  .status { font-size: 12px; }
  .sec { margin: 16px 0 8px; }
  .list { overflow: hidden; }
  .cli-row { display: flex; align-items: center; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--border); }
  .cli-row:last-child { border-bottom: 0; }
  .ver { font-size: 11.5px; margin-top: 2px; }
  .tiny { padding: 4px 10px; font-size: 11.5px; }
</style>
