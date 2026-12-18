<script lang="ts" module>
  import DOMPurify from 'dompurify'
  import { Marked } from 'marked'

  const escape = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!)
  const marked = new Marked({
    gfm: true,
    breaks: true,
    renderer: {
      code({ text, lang }) {
        const name = escape((lang ?? '').split(/\s/)[0])
        return `<figure><figcaption><span>${name}</span><button type="button">Copiar</button></figcaption><pre><code>${escape(text)}</code></pre></figure>`
      },
    },
  })
  // O texto vem de um modelo: nada de script, estilo, formulário ou imagem remota (que vazaria dados pela URL).
  const render = (text: string) =>
    DOMPurify.sanitize(marked.parse(text, { async: false }), {
      FORBID_TAGS: ['style', 'img', 'form', 'iframe', 'video', 'audio', 'svg', 'math', 'textarea', 'select'],
      FORBID_ATTR: ['style', 'class', 'id', 'name'],
    })
</script>

<script lang="ts">
  import { openUrl } from '@tauri-apps/plugin-opener'

  let { text, onfile }: { text: string; onfile?: (path: string) => void } = $props()

  function click(e: MouseEvent) {
    const el = e.target as HTMLElement
    const link = el.closest('a')
    if (link) {
      e.preventDefault()
      const href = link.getAttribute('href') ?? ''
      if (/^(https?|mailto):/i.test(href)) void openUrl(href)
      else if (href && !href.startsWith('#')) onfile?.(decodeURI(href))
      return
    }
    const copy = el.closest<HTMLButtonElement>('figcaption button')
    if (copy) {
      void navigator.clipboard.writeText(copy.closest('figure')?.querySelector('code')?.textContent ?? '')
      copy.textContent = 'Copiado'
      setTimeout(() => (copy.textContent = 'Copiar'), 1500)
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="md" onclick={click}>{@html render(text)}</div>

<style>
  .md { user-select: text; overflow-wrap: anywhere; line-height: 1.6; }
  .md :global(> :first-child) { margin-top: 0; }
  .md :global(> :last-child) { margin-bottom: 0; }
  .md :global(p), .md :global(ul), .md :global(ol), .md :global(table), .md :global(blockquote), .md :global(figure) { margin: 0 0 10px; }
  .md :global(h1), .md :global(h2), .md :global(h3), .md :global(h4) { margin: 18px 0 6px; font-size: 14px; line-height: 1.35; }
  .md :global(h1) { font-size: 17px; }
  .md :global(h2) { font-size: 15.5px; }
  .md :global(ul), .md :global(ol) { padding-left: 22px; }
  .md :global(li) { margin: 3px 0; }
  .md :global(li:has(> input)) { list-style: none; margin-left: -20px; }
  .md :global(a) { color: var(--blood-400); text-underline-offset: 2px; }
  .md :global(code) { font-family: var(--font-mono); font-size: 12px; padding: 1px 5px; border-radius: 5px; background: var(--surface-2); border: 1px solid var(--border); }
  .md :global(figure) { border: 1px solid var(--border); border-radius: var(--radius-control); overflow: hidden; background: var(--code-bg); }
  .md :global(figcaption) { display: flex; justify-content: space-between; align-items: center; padding: 5px 10px; font-family: var(--font-mono); font-size: 10.5px; text-transform: uppercase; letter-spacing: 0.08em; color: var(--text-3); background: var(--surface-1); border-bottom: 1px solid var(--border); }
  .md :global(figcaption button:hover) { color: var(--text); }
  .md :global(pre) { margin: 0; padding: 10px 12px; overflow-x: auto; line-height: 1.5; }
  .md :global(pre code) { padding: 0; background: none; border: 0; overflow-wrap: normal; }
  .md :global(blockquote) { padding-left: 12px; border-left: 2px solid var(--blood-500); color: var(--text-2); }
  .md :global(table) { display: block; overflow-x: auto; border-collapse: collapse; }
  .md :global(th), .md :global(td) { padding: 5px 10px; border: 1px solid var(--border); text-align: left; }
  .md :global(th) { background: var(--surface-2); font-family: var(--font-mono); font-size: 11px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--text-2); }
  .md :global(hr) { border: 0; border-top: 1px solid var(--border); margin: 16px 0; }
</style>
