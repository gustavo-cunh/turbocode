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
  <span class="plus tnum">+{count('+')}</span><span class="less tnum">−{count('-')}</span>
</div>
<pre>{#each lines.slice(0, MAX) as l}<span class={kind(l)}>{l || ' '}</span>{/each}</pre>
{#if lines.length > MAX}<p class="muted more">Mais {lines.length - MAX} linhas. Veja tudo no Git.</p>{/if}

<style>
  .file { display: flex; gap: 8px; align-items: center; padding: 6px 12px; font-size: 12px; background: var(--surface-1); border-bottom: 1px solid var(--border); }
  .path { font-family: var(--font-mono); color: var(--text); }
  .path:hover { text-decoration: underline; color: var(--blood-400); }
  .plus { color: var(--ok); font-size: 11px; }
  .less { color: var(--down); font-size: 11px; }
  pre { margin: 0; padding: 5px 0; max-height: 340px; overflow: auto; font: 12px/1.5 var(--font-mono); user-select: text; background: var(--code-bg); }
  pre span { display: block; min-width: max-content; padding: 0 12px; white-space: pre; color: var(--text-2); }
  pre .add { background: var(--diff-add-bg); color: var(--diff-add-fg); }
  pre .del { background: var(--diff-del-bg); color: var(--diff-del-fg); }
  pre .hunk { color: var(--text-3); }
  .more { padding: 4px 12px 8px; font-size: 12px; }
</style>
