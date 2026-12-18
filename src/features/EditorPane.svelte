<script lang="ts" module>
  import type { editor } from 'monaco-editor'
  /** Cursor e rolagem por arquivo, para voltar ao mesmo ponto. */
  const views = new Map<string, editor.ICodeEditorViewState | null>()
</script>

<script lang="ts">
  import { app, type Doc, type Project } from '../stores/app.svelte'
  import { theme } from '../stores/theme.svelte'
  import { settings } from '../stores/settings.svelte'
  import { autosaver } from '../stores/timing'
  import { toast } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'
  import ConflictView from './github/ConflictView.svelte'
  import DiffView from './DiffView.svelte'
  import { options } from './monaco-options'

  let { p, onclose }: { p: Project; onclose: () => void } = $props()
  const doc = $derived(p.doc)
  const name = (d: Doc) => (d.kind === 'chat' || d.kind === 'conflicts' ? d.path : d.path.split('/').pop())

  function fileEditor(el: HTMLElement, d: Doc) {
    let stop = () => {}
    let gone = false
    void import('./monaco').then(({ monaco, language, monacoTheme }) => {
      if (gone) return
      const lang = language(d.path)
      const model = monaco.editor.createModel(d.text, lang)
      model.updateOptions({ tabSize: settings.tabSize })
      const ed = monaco.editor.create(el, {
        ...options,
        model,
        theme: monacoTheme(theme.dark),
        fontSize: settings.fontSize,
        wordWrap: settings.wordWrap,
        minimap: { enabled: settings.minimap },
        lineNumbers: settings.lineNumbers,
        fontLigatures: settings.fontLigatures,
      })
      const key = `${p.ws.id}:${d.key}`
      const view = views.get(key)
      if (view) ed.restoreViewState(view)
      let loading = false
      // Arquivo fechado sem salvar, ou aba de projeto fechada: não há mais o que gravar.
      const open = () => app.projects.includes(p) && p.docs.includes(d)
      const auto = autosaver(() => {
        if (settings.autoSave && open() && d.text !== d.saved && !d.conflict) void p.save(d)
      })
      model.onDidChangeContent(() => {
        if (loading) return
        d.text = model.getValue()
        auto.touch()
      })
      const syncCursor = () => {
        const pos = ed.getPosition()
        if (pos) settings.cursor = { line: pos.lineNumber, col: pos.column, lang }
      }
      syncCursor()
      ed.onDidChangeCursorPosition(syncCursor)
      ed.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => void p.save(d))
      ed.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyW, () => void p.closeDoc(d.key))
      ed.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyL, () => {
        const sel = ed.getSelection()
        const start = sel?.startLineNumber ?? ed.getPosition()?.lineNumber ?? 1
        const end = sel?.endLineNumber ?? start
        const raw = sel && !sel.isEmpty() ? model.getValueInRange(sel) : model.getLineContent(start)
        const snippet = `Contexto de \`${d.path}:${start}${end !== start ? `-${end}` : ''}\`:\n\`\`\`${lang}\n${raw}\n\`\`\``
        void p.sendPromptToActive(snippet).then((ok) => {
          if (ok) {
            p.aiDock.open = true
            toast(`Trecho de ${d.path} enviado à IA ativa.`)
          } else {
            void navigator.clipboard.writeText(snippet)
            p.aiDock.open = true
            toast('Nenhuma IA rodando — trecho copiado para a área de transferência.')
          }
        })
      })
      const off = $effect.root(() => {
        $effect(() => {
          monaco.editor.setTheme(monacoTheme(theme.dark))
        })
        $effect(() => {
          ed.updateOptions({
            fontSize: settings.fontSize,
            wordWrap: settings.wordWrap,
            minimap: { enabled: settings.minimap },
            lineNumbers: settings.lineNumbers,
            fontLigatures: settings.fontLigatures,
          })
          model.updateOptions({ tabSize: settings.tabSize })
        })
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
        auto.flush()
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
</script>

<div class="bar">
  <div class="tabs" role="tablist">
    {#each p.docs as d (d.key)}
      <div class="tab" class:on={d.key === p.active} role="presentation" onauxclick={(e) => e.button === 1 && p.closeDoc(d.key)}>
        <button role="tab" aria-selected={d.key === p.active} title={d.path} class="ell" onclick={() => (p.active = d.key)}>
          {name(d)}{#if d.kind === 'diff'}{' '}<span class="muted">{d.note}</span>{/if}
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
      <DiffView path={doc.path} diff={doc.diff!} />
    {:else if doc.kind === 'conflicts'}
      <ConflictView {p} />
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
  .bar { display: flex; align-items: center; height: 36px; flex: none; padding-right: 6px; background: var(--surface-1); border-bottom: 1px solid var(--border); }
  .tabs { flex: 1; min-width: 0; height: 100%; display: flex; overflow-x: auto; scrollbar-width: none; }
  .tab {
    display: flex; align-items: center; height: 100%; max-width: 220px; flex: none; padding-right: 4px;
    color: var(--text-3); border-right: 1px solid var(--border); font-size: 12.5px;
    transition: background-color 120ms ease, color 120ms ease;
  }
  .tab:hover { color: var(--text-2); background: var(--surface-2); }
  .tab.on { background: var(--bg); color: var(--text); box-shadow: inset 0 2px 0 var(--blood-500); }
  .tab button:first-child { height: 100%; padding: 0 4px 0 12px; font-family: var(--font-mono); font-size: 12px; }
  .x { width: 20px; height: 20px; }
  .mark { display: none; width: 7px; height: 7px; border-radius: 50%; background: var(--blood-400); }
  .x.dirty:not(:hover) .mark { display: block; }
  .x.dirty:not(:hover) :global(svg) { display: none; }
  .ed { flex: 1; min-height: 0; }
  .warn {
    display: flex; align-items: center; gap: 8px; padding: 7px 12px;
    background: var(--warn-bg); border-bottom: 1px solid var(--warn-border); color: var(--warn); font-size: 12.5px;
  }
  .chat { padding: 18px 22px; user-select: text; }
  .chat > * { max-width: 76ch; }
  .chead { display: flex; align-items: flex-start; gap: 12px; margin-bottom: 14px; }
  .chead h2 { font-size: 16px; font-weight: 600; letter-spacing: -0.015em; overflow-wrap: anywhere; }
  article { padding: 10px 0; }
  article h3 { font-family: var(--font-mono); font-size: 11px; letter-spacing: 0.08em; text-transform: uppercase; color: var(--blood-400); margin-bottom: 4px; }
  article.user { background: var(--surface-1); border: 1px solid var(--border); border-radius: var(--radius-card); padding: 10px 14px; }
  article.user h3 { color: var(--text-3); }
  article p { white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.55; }
</style>
