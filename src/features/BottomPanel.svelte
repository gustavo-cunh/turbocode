<script lang="ts">
  import { app, TERMINAL, type Project } from '../stores/app.svelte'
  import { openMenu } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'
  import TerminalView from './TerminalView.svelte'
  import BusPanel from './BusPanel.svelte'

  let { p }: { p: Project } = $props()
  const current = $derived(p.terminals.find((t) => t.id === p.bottom.terminal))

  const pick = (e: MouseEvent) =>
    openMenu(e, app.shells.filter((s) => s.id !== 'direct').map((s) => ({
      label: s.name, hint: s.available ? '' : 'não instalado', run: () => s.available && p.create(TERMINAL, { shell: s.id }),
    })))
</script>

<div class="bar">
  <button class="tab" class:on={p.bottom.tab === 'bus'} onclick={() => (p.bottom.tab = 'bus')}>Conversas entre agentes</button>
  {#each p.terminals as t (t.id)}
    <span class="tab" class:on={p.bottom.tab === 'terminal' && current?.id === t.id}>
      <button onclick={() => (p.bottom = { open: true, tab: 'terminal', terminal: t.id })}>{t.title} <span class="muted">{t.shell}</span></button>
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
{:else if current}
  {#key `${current.id}:${p.runs[current.id] ?? 0}`}
    <TerminalView {p} s={current} focused />
  {/key}
{:else}
  <p class="empty">Nenhum terminal aberto.</p>
{/if}

<style>
  .bar { display: flex; align-items: center; gap: 2px; height: 34px; flex: none; padding: 0 6px; background: var(--panel); border-bottom: 1px solid var(--line); }
  .tab { display: flex; align-items: center; gap: 4px; height: 100%; padding: 0 8px; color: var(--muted); white-space: nowrap; }
  .tab.on { color: var(--text); box-shadow: inset 0 -2px var(--accent); }
  .tab button:first-child { height: 100%; }
</style>