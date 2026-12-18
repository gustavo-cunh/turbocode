<script lang="ts">
  // Dica de primeiro uso. Dispensada uma vez, não volta.
  import type { Snippet } from 'svelte'
  import Icon from '../../ui/Icon.svelte'
  let { id, children }: { id: string; children: Snippet } = $props()
  // svelte-ignore state_referenced_locally
  let seen = $state(localStorage.getItem(`hint.${id}`) === '1')
</script>

{#if !seen}
  <div class="hint">
    <p class="grow">{@render children()}</p>
    <button class="ib" aria-label="Dispensar dica" onclick={() => { seen = true; localStorage.setItem(`hint.${id}`, '1') }}><Icon name="close" size={12} /></button>
  </div>
{/if}

<style>
  .hint {
    display: flex; align-items: flex-start; gap: 6px; padding: 8px 8px 8px 10px;
    border-radius: var(--radius-control); border: 1px solid var(--border-strong);
    background: var(--surface-2); color: var(--text-2); font-size: 12px;
  }
</style>
