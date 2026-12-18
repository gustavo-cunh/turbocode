<script lang="ts" module>
  import type { editor } from 'monaco-editor'
  /** Cursor e rolagem por arquivo, para voltar ao mesmo ponto. */
  const views = new Map<string, editor.ICodeEditorViewState | null>()
</script>

<script lang="ts">
  import { app, type Doc, type Project } from '../stores/app.svelte'
  import Icon from '../ui/Icon.svelte'

  let { p, onclose }: { p: Project; onclose: () => void } = $props()
  const doc = $derived(p.doc)
  const name = (d: Doc) => (d.kind === 'chat' ? d.path : d.path.split('/').pop())

  const options: editor.IEditorOptions = {
    automaticLayout: true,
    fontFamily: "'Cascadia Mono', Consolas, monospace",
    fontSize: 13,
    minimap: { enabled: false },
    scrollBeyondLastLine: false,
    renderWhitespace: 'selection',
    fixedOverflowWidgets: true,
  }

  function fileEditor(el: HTMLElement, d: Doc) {
    let stop = () => {}
    let gone = false
    void import('./monaco').then(({ monaco, language }) => {
      if (gone) return
      const model = monaco.editor.createModel(d.text, language(d.path))
      const ed = monaco.editor.create(el, { ...options, model, theme: 'epm' })
      const key = `${p.ws.id}:${d.key}`
      const view = views.get(key)
      if (view) ed.restoreViewState(view)
      let loading = false
      model.onDidChangeContent(() => {
        if (!loading) d.text = model.getValue()
      })
      ed.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => void p.save(d))
      ed.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyW, () => void p.closeDoc(d.key))
      const off = $effect.root(() => {
        // Recarregado do disco.
        $effect(() => {
          if (d.text === model.getValue()) return
          loading = true
          model.pushEditOperations([], [{ range: model.getFullModelRange(), text: d.text }], () => null)
          loading = false
        })
        $effect(() => {
          if (!d.reveal) return
          const at = { lineNumber: d.reveal.line, column: d.reveal.column }
          ed.setPosition(at)
          ed.revealPositionInCenter(at)
          ed.focus()
        })
      })
      ed.focus()
      stop = () => {
        views.set(key, ed.saveViewState())
        d.reveal = undefined
        off()
        ed.dispose()
        model.dispose()
      }
    })
    return {
      destroy() {
        gone = true
        stop()
      },
    }
  }

  function diffEditor(el: HTMLElement, d: Doc) {
    let stop = () => {}
    let gone = false
    void import('./monaco').then(({ monaco, language }) => {
      if (gone) return
      const lang = language(d.path)
      const original = monaco.editor.createModel(d.diff!.original, lang)
      const modified = monaco.editor.createModel(d.diff!.modified, lang)
      const ed = monaco.editor.createDiffEditor(el, {
        ...options,
        readOnly: true,
        theme: 'epm',
        hideUnchangedRegions: { enabled: true },
      })
      ed.setModel({ original, modified })
      stop = () => {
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

<div class="bar">
  <div class="tabs" role="tablist">
    {#each p.docs as d (d.key)}
      <div class="tab" class:on={d.key === p.active} role="presentation" onauxclick={(e) => e.button === 1 && p.closeDoc(d.key)}>
        <button role="tab" aria-selected={d.key === p.active} title={d.path} class="ell" onclick={() => (p.active = d.key)}>
          {name(d)}{#if d.kind === 'diff'}{' '}<span class="muted">{d.staged ? '(preparado)' : '(alterações)'}</span>{/if}
        </button>
        <button class="ib x" class:dirty={d.kind === 'file' && d.text !== d.saved} aria-label="Fechar {name(d)}" onclick={() => p.closeDoc(d.key)}>
          <span class="mark"></span><Icon name="close" size={12} />
        </button>
      </div>
    {/each}
  </div>
  <button class="ib" aria-label="Fechar painel do editor" title="Fechar painel" onclick={onclose}><Icon name="close" size={14} /></button>
</div>
{#if doc?.conflict}
  <div class="warn" role="alert">
    <span class="grow">Este arquivo mudou no disco e você tem alterações não salvas.</span>
    <button class="btn" onclick={() => p.save(doc)}>Resolver</button>
  </div>
{/if}
{#if doc}
  {#key doc}
    {#if doc.kind === 'file'}
      <div class="ed" use:fileEditor={doc}></div>
    {:else if doc.kind === 'diff'}
      <div class="ed" use:diffEditor={doc}></div>
    {:else if doc.chat}
      {@const c = doc.chat.conversation}
      {@const a = app.agent(c.agentId)}
      <div class="scroll chat">
        <div class="chead">
          <div class="grow">
            <h2>{c.title}</h2>
            <p class="muted">{a?.name}, {app.profile(c.profileId).name}, {new Date(c.updatedAt).toLocaleString('pt-BR')}</p>
          </div>
          {#if a?.resume.byId.length}
            <button class="btn primary" onclick={() => p.create(c.agentId, { nativeId: c.id, profileId: c.profileId, title: c.title.slice(0, 40), mode: 'resume', beside: true })}>Retomar</button>
          {/if}
        </div>
        {#each doc.chat.messages as m}
          <article class={m.role}><h3>{m.role === 'user' ? 'Você' : a?.name}</h3><p>{m.text}</p></article>
        {:else}
          <p class="empty">A transcrição desta conversa não está disponível.{c.preview ? ` Início: ${c.preview}` : ''}</p>
        {/each}
      </div>
    {/if}
  {/key}
{:else}
  <p class="empty">Nenhum arquivo aberto.</p>
{/if}

<style>
  .bar { display: flex; align-items: center; height: 34px; flex: none; padding-right: 6px; background: var(--panel); border-bottom: 1px solid var(--line); }
  .tabs { flex: 1; min-width: 0; height: 100%; display: flex; overflow-x: auto; scrollbar-width: none; }
  .tab { display: flex; align-items: center; height: 100%; max-width: 220px; flex: none; padding-right: 4px; color: var(--muted); border-right: 1px solid var(--line); }
  .tab.on { background: var(--bg); color: var(--text); }
  .tab button:first-child { height: 100%; padding: 0 4px 0 12px; }
  .x { width: 20px; height: 20px; }
  .mark { display: none; width: 8px; height: 8px; border-radius: 50%; background: var(--text); }
  .x.dirty:not(:hover) .mark { display: block; }
  .x.dirty:not(:hover) :global(svg) { display: none; }
  .ed { flex: 1; min-height: 0; }
  .warn { display: flex; align-items: center; gap: 8px; padding: 6px 12px; background: #3a3020; color: #f0d9ac; }
  .chat { padding: 18px 22px; user-select: text; }
  .chat > * { max-width: 76ch; }
  .chead { display: flex; align-items: flex-start; gap: 12px; margin-bottom: 14px; }
  .chead h2 { font-size: 17px; overflow-wrap: anywhere; }
  article { padding: 10px 0; }
  article h3 { font-size: 12px; color: var(--accent); }
  article.user { background: var(--panel); border-radius: 8px; padding: 10px 14px; }
  article.user h3 { color: var(--muted); }
  article p { white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.55; }
</style>
