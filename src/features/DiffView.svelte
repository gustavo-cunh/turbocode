<script lang="ts">
  import type { GitDiff } from '../stores/types'
  import { theme } from '../stores/theme.svelte'
  import { options } from './monaco-options'

  let { path, diff, before = 'Antes', after = 'Depois', columns = false }: {
    path: string; diff: GitDiff; before?: string; after?: string
    /** Sempre lado a lado, mesmo em pouco espaço: quem usa põe um título sobre cada lado. */
    columns?: boolean
  } = $props()

  function editor(el: HTMLElement) {
    let stop = () => {}
    let gone = false
    void import('./monaco').then(({ monaco, language, monacoTheme }) => {
      if (gone) return
      const lang = language(path)
      const original = monaco.editor.createModel(diff.original, lang)
      const modified = monaco.editor.createModel(diff.modified, lang)
      const ed = monaco.editor.createDiffEditor(el, {
        ...options, readOnly: true, theme: monacoTheme(theme.dark), hideUnchangedRegions: { enabled: true },
        useInlineViewWhenSpaceIsLimited: !columns,
      })
      ed.setModel({ original, modified })
      const off = $effect.root(() => {
        $effect(() => {
          monaco.editor.setTheme(monacoTheme(theme.dark))
        })
      })
      stop = () => {
        off()
        ed.dispose()
        original.dispose()
        modified.dispose()
      }
    })
    return {
      destroy() {
        gone = true
        stop()
      },
    }
  }
</script>

{#if diff.image}
  <div class="images">
    {#each [[before, diff.original], [after, diff.modified]] as [label, src]}
      <figure>
        <figcaption class="muted">{label}</figcaption>
        {#if src}<img {src} alt="{label}: {path}" />{:else}<p class="muted">Não existe</p>{/if}
      </figure>
    {/each}
  </div>
{:else}
  <div class="ed" use:editor></div>
{/if}

<style>
  .ed { flex: 1; min-height: 0; }
  .images { flex: 1; min-height: 0; display: grid; grid-template-columns: 1fr 1fr; gap: 1px; background: var(--line); }
  figure { margin: 0; padding: 12px; min-width: 0; min-height: 0; display: flex; flex-direction: column; gap: 10px; align-items: center; background: var(--bg); }
  img { max-width: 100%; min-height: 0; max-height: calc(100% - 28px); object-fit: contain; background: repeating-conic-gradient(var(--surface-3) 0 25%, var(--surface-2) 0 50%) 0 0 / 16px 16px; border: 1px solid var(--border); border-radius: var(--radius-control); }
</style>
