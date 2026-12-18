<script lang="ts">
  import { app, type Project } from '../stores/app.svelte'
  import { settings } from '../stores/settings.svelte'
  import Icon from './Icon.svelte'

  let { p }: { p: Project } = $props()

  const running = $derived(p.agentSessions.filter((s) => p.running(s)))
  const working = $derived(running.filter((s) => s.status === 'working').length)
  const awaiting = $derived(running.filter((s) => s.status === 'awaiting').length)
  const changesCount = $derived(p.git?.changes.length ?? 0)
</script>

<footer class="sbar" aria-label="Barra de status">
  {#if p.git?.isRepo}
    <button class="cell" title="Versões e GitHub (Ctrl+Shift+G)" onclick={() => (p.view = 'git')}>
      <Icon name="git" size={12} />
      <span class="tnum">{p.git.line || 'HEAD'}</span>
      {#if changesCount}<span class="chg tnum">{changesCount}</span>{/if}
    </button>
  {/if}

  <button class="cell" class:hot={awaiting > 0} title="Ver os agentes deste projeto"
    onclick={() => { p.aiDock.open = true; p.aiDock.mode = 'orchestrator' }}>
    <span class="dot" class:working={working > 0} class:awaiting={awaiting > 0} class:idle={working === 0 && awaiting === 0}></span>
    <span class="tnum">
      {running.length} {running.length === 1 ? 'IA ativa' : 'IAs ativas'}
      {#if awaiting > 0}· {awaiting} aguardando{:else if working > 0}· {working} rodando{/if}
    </span>
  </button>

  <button class="cell" title="Busca rápida de arquivos (Ctrl+P)" onclick={() => (app.palette = 'files')}>
    <span class="muted">Ctrl+P</span>
  </button>

  <span class="grow"></span>

  {#if p.doc?.kind === 'file'}
    <span class="cell tnum muted">Linha {settings.cursor.line}, coluna {settings.cursor.col}</span>
    <button class="cell tnum muted" title="Configurar indentação" onclick={() => (app.settingsDialog = true)}>
      Espaços: {settings.tabSize}
    </button>
    <span class="cell tnum muted">UTF-8</span>
    {#if settings.cursor.lang}<span class="cell muted lang">{settings.cursor.lang}</span>{/if}
  {/if}

  <button class="cell" class:ok={settings.autoSave} title="Ligar ou desligar o salvamento automático"
    onclick={() => settings.update('autoSave', !settings.autoSave)}>
    <span class="tnum">Salvar sozinho: {settings.autoSave ? 'sim' : 'não'}</span>
  </button>

  <button class="cell" title="Configurações (Ctrl+,)" aria-label="Configurações" onclick={() => (app.settingsDialog = true)}>
    <Icon name="gear" size={12} />
  </button>
</footer>

<style>
  .sbar {
    height: 24px; flex: none; display: flex; align-items: center; gap: 2px; padding: 0 6px;
    background: var(--surface-1); border-top: 1px solid var(--border); font-size: 11px; color: var(--text-2);
  }
  .cell {
    display: inline-flex; align-items: center; gap: 5px; height: 20px; padding: 0 7px;
    border-radius: 4px; color: var(--text-2); white-space: nowrap;
  }
  button.cell:hover { background: var(--surface-2); color: var(--text); }
  .chg { color: var(--warn); font-weight: 600; }
  .hot { color: var(--warn); }
  .ok { color: var(--ok); }
  .lang { font-family: var(--font-mono); text-transform: uppercase; font-size: 10px; }
</style>
