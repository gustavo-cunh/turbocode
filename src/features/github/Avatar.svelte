<script lang="ts">
  import type { GhAccount } from '../../stores/types'
  let { a, size = 20 }: { a: GhAccount; size?: number } = $props()
  let broken = $state(false)
</script>

{#if a.avatar && !broken}
  <img src={a.avatar} alt="" width={size} height={size} onerror={() => (broken = true)} />
{:else}
  <span style:width="{size}px" style:height="{size}px" style:font-size="{size * 0.5}px" aria-hidden="true">{a.login[0]?.toUpperCase()}</span>
{/if}

<style>
  img, span { border-radius: 50%; flex: none; }
  span { display: inline-grid; place-items: center; background: var(--surface-3); border: 1px solid var(--border-strong); color: var(--text); font-family: var(--font-mono); font-weight: 600; }
</style>
