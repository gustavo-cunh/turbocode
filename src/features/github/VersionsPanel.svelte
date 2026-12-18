<script lang="ts">
  import type { Project } from '../../stores/app.svelte'
  import { gh } from '../../stores/github.svelte'
  import { mode, tip, w } from '../../stores/text.svelte'
  import { openMenu } from '../../stores/ui.svelte'
  import Icon from '../../ui/Icon.svelte'
  import GitPanel from '../GitPanel.svelte'
  import ChangesTab from './ChangesTab.svelte'
  import HistoryTab from './HistoryTab.svelte'
  import ReviewTab from './ReviewTab.svelte'
  import { newLine } from './actions'

  let { p }: { p: Project } = $props()
  const tabs = [['changes', 'changes'], ['history', 'history'], ['review', 'review']] as const

  function more(e: MouseEvent) {
    openMenu(e, [
      ...(p.git?.isRepo
        ? [
            { label: `${w('newLine')}…`, run: () => void newLine(p) },
            { label: `${w('join')}…`, run: () => void gh.join(p) },
            { label: 'Conta deste projeto…', run: () => void gh.chooseAccount(p) },
            { separator: true },
          ]
        : []),
      { label: 'Minhas contas do GitHub…', run: () => void gh.manage() },
      { label: 'Modo avançado', checked: mode.advanced, run: () => void gh.setAdvanced(!mode.advanced) },
    ])
  }
</script>

<div class="panel-head">
  <div class="tabs grow" role="tablist">
    {#each tabs as [id, word]}
      <button role="tab" aria-selected={p.gitTab === id} class:on={p.gitTab === id} title={tip(word)} onclick={() => (p.gitTab = id)}>{w(word)}</button>
    {/each}
  </div>
  <button class="ib" aria-label="Mais opções" title="Mais opções" onclick={more}><Icon name="gear" size={15} /></button>
</div>
{#if p.gitError.startsWith('@NO_GIT')}
  <div class="empty">
    <p>Falta instalar o Git, o programa gratuito que guarda as versões do seu projeto.</p>
    <button class="btn primary" style:margin-top="10px" onclick={() => gh.installGit().then(() => p.refreshGit())}>Instalar o Git</button>
  </div>
{:else if p.gitTab === 'changes'}
  {#if mode.advanced}<GitPanel {p} />{:else}<ChangesTab {p} />{/if}
{:else if p.gitTab === 'history'}
  <HistoryTab {p} />
{:else}
  <ReviewTab {p} />
{/if}

<style>
  .tabs { display: flex; gap: 4px; min-width: 0; margin-left: -4px; overflow: hidden; }
  .tabs button {
    padding: 4px 9px; border-radius: var(--radius-control); border: 1px solid transparent;
    font-family: var(--font-mono); font-size: 10.5px; font-weight: 500; letter-spacing: 0.08em; text-transform: uppercase;
    color: var(--text-3); white-space: nowrap; transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
  }
  .tabs button:hover { color: var(--text); border-color: var(--border-strong); background: var(--surface-2); }
  .tabs button.on {
    color: var(--text);
    background: var(--blood-900);
    border-color: color-mix(in srgb, var(--blood-500) 60%, transparent);
  }
</style>
