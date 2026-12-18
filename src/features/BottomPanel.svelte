<script lang="ts">
  import { app, TERMINAL, type Project } from '../stores/app.svelte'
  import { openMenu } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'
  import TerminalView from './TerminalView.svelte'
  import BusPanel from './BusPanel.svelte'
  import CommandsPanel from './CommandsPanel.svelte'
  import ProcessesPanel from './ProcessesPanel.svelte'

  let { p }: { p: Project } = $props()
  const current = $derived(p.terminals.find((t) => t.id === p.bottom.terminal))

  const pick = (e: MouseEvent) =>
    openMenu(e, app.shells.filter((s) => s.id !== 'direct').map((s) => ({
      label: s.name, hint: s.available ? '' : 'não instalado', run: () => s.available && p.create(TERMINAL, { shell: s.id }),
    })))
</script>

<div class="bar">
  <button class="tab" class:on={p.bottom.tab === 'bus'} onclick={() => (p.bottom.tab = 'bus')}>Conversas entre agentes</button>
  <button class="tab" class:on={p.bottom.tab === 'processes'} onclick={() => (p.bottom.tab = 'processes')}>Servidores locais</button>
  <button class="tab" class:on={p.bottom.tab === 'commands'} onclick={() => (p.bottom.tab = 'commands')}>Comandos dos agentes</button>
  {#each p.terminals as t (t.id)}
    <span class="tab" class:on={p.bottom.tab === 'terminal' && current?.id === t.id}>
      <button onclick={() => { p.quiet = ''; p.bottom = { open: true, tab: 'terminal', terminal: t.id } }}>{t.title} <span class="muted">{t.shell}</span></button>
      <button class="ib" aria-label="Fechar {t.title}" onclick={() => p.remove(t.id)}><Icon name="close" size={12} /></button>
    </span>
  {/each}
  <button class="ib" aria-label="Novo terminal" title="Novo terminal (botão direito: escolher shell)" onclick={() => p.create(TERMINAL)} oncontextmenu={pick}><Icon name="plus" /></button>
  <button class="ib" aria-label="Escolher shell" title="Escolher shell" onclick={pick}><Icon name="down" size={13} /></button>
  <span class="grow"></span>
  <button class="ib" aria-label="Fechar painel inferior" onclick={() => (p.bottom.open = false)}><Icon name="close" size={14} /></button>
</div>
{#if p.bottom.tab === 'bus'}
  <BusPanel {p} />
{:else if p.bottom.tab === 'processes'}
  <ProcessesPanel {p} />
{:else if p.bottom.tab === 'commands'}
  <CommandsPanel {p} />
{:else if current}
  {#key `${current.id}:${p.runs[current.id] ?? 0}`}
    <TerminalView {p} s={current} focused={p.quiet !== current.id} />
  {/key}
{:else}
  <p class="empty">Nenhum terminal aberto.</p>
{/if}

<style>
  .bar { display: flex; align-items: center; gap: 2px; height: 36px; flex: none; padding: 0 6px; background: var(--surface-1); border-bottom: 1px solid var(--border); }
  .tab {
    display: flex; align-items: center; gap: 4px; height: 100%; padding: 0 10px;
    font-family: var(--font-mono); font-size: 11px; letter-spacing: 0.06em; text-transform: uppercase;
    color: var(--text-3); white-space: nowrap; transition: color 120ms ease, background-color 120ms ease;
  }
  .tab:hover { color: var(--text-2); background: var(--surface-2); }
  .tab.on { color: var(--text); box-shadow: inset 0 -2px 0 var(--blood-500); }
  .tab button:first-child { height: 100%; }
</style>