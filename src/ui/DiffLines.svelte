<script lang="ts">
  import type { FileDiff } from '../stores/types'
  let { d, onfile }: { d: FileDiff; onfile: (path: string) => void } = $props()
  const MAX = 400
  const lines = $derived(d.diff.split('\n').filter((l) => !/^(---|\+\+\+) /.test(l)))
  const count = (sign: string) => lines.filter((l) => l.startsWith(sign)).length
  const kind = (l: string) => ({ '+': 'add', '-': 'del', '@': 'hunk' })[l[0]] ?? ''
</script>

<div class="file">
  <button class="path ell" title={d.path} onclick={() => onfile(d.path)}>{d.path}</button>
  <span class="plus">+{count('+')}</span><span class="less">−{count('-')}</span>
</div>
<pre>{#each lines.slice(0, MAX) as l}<span class={kind(l)}>{l || ' '}</span>{/each}</pre>
{#if lines.length > MAX}<p class="muted more">Mais {lines.length - MAX} linhas. Veja tudo no Git.</p>{/if}

<style>
  .file { display: flex; gap: 8px; align-items: center; padding: 5px 12px; font-size: 12px; }
  .path { font-family: var(--mono); color: var(--text); }
  .path:hover { text-decoration: underline; }
  .plus { color: var(--good); }
  .less { color: var(--bad); }
  pre { margin: 0; padding: 4px 0; max-height: 340px; overflow: auto; font: 12px/1.5 var(--mono); user-select: text; background: #121417; }
  pre span { display: block; min-width: max-content; padding: 0 12px; white-space: pre; color: #aeb5bd; }
  pre .add { background: #7fbf7a1f; color: #b5dcb2; }
  pre .del { background: #e5736b1f; color: #efb3ae; }
  pre .hunk { color: var(--muted); }
  .more { padding: 4px 12px 8px; font-size: 12px; }
</style>
