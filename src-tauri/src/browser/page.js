// Roda num mundo isolado da página: ela não vê nem altera estas funções e referências.
(() => {
  const MAX = 14000
  const CLICK = 'a[href],button,input:not([type=hidden]),select,textarea,summary,[contenteditable=""],[contenteditable=true],' +
    '[role=button],[role=link],[role=tab],[role=checkbox],[role=radio],[role=menuitem],[role=option],[role=switch],[role=combobox],[role=textbox],[onclick]'
  const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'HEAD', 'META', 'LINK'])
  const tc = (globalThis.__tc = { els: [] })
  const short = (s, n = 120) => {
    s = (s ?? '').replace(/\s+/g, ' ').trim()
    return s.length > n ? s.slice(0, n) + '…' : s
  }
  const style = (e) => e.ownerDocument.defaultView.getComputedStyle(e)
  const pointer = (e) => style(e).cursor === 'pointer' && !(e.parentElement && style(e.parentElement).cursor === 'pointer')
  const field = (e) => ['INPUT', 'SELECT', 'TEXTAREA'].includes(e.tagName)

  // O rótulo costuma envolver o próprio campo, e as opções de uma lista não são o nome dela.
  const labelText = (l) => [...l.childNodes].filter((n) => !n.contains(l.control)).map((n) => n.textContent).join(' ').trim() || l.textContent

  function name(e) {
    const by = e.getAttribute('aria-labelledby')?.split(/\s+/).map((i) => e.ownerDocument.getElementById(i)?.textContent).join(' ')
    const label = field(e) ? [...(e.labels ?? [])].map(labelText).join(' ') : ''
    return short(e.getAttribute('aria-label') || by || label || (field(e) ? '' : e.innerText) || e.placeholder || e.alt || e.title ||
      e.querySelector?.('img[alt]')?.alt || e.name || '')
  }
  function describe(e) {
    const type = e.tagName === 'INPUT' ? e.type : ''
    const inputs = { checkbox: 'caixa', radio: 'opção', submit: 'botão', button: 'botão', reset: 'botão', file: 'arquivo' }
    const tags = { A: 'link', BUTTON: 'botão', SELECT: 'lista', TEXTAREA: 'campo', SUMMARY: 'expandir' }
    const kind = e.getAttribute('role') || tags[e.tagName] || (type ? (inputs[type] ?? `campo ${type}`) : 'clicável')
    const extra = []
    if (['submit', 'button', 'reset'].includes(type)) extra.push(short(e.value))
    else if (type === 'password') extra.push(e.value ? 'preenchido' : 'vazio')
    else if (type === 'checkbox' || type === 'radio') extra.push(e.checked ? 'marcado' : 'desmarcado')
    else if (e.tagName === 'SELECT') {
      extra.push(`escolhido: ${short(e.selectedOptions[0]?.text)}`, `opções: ${short([...e.options].map((o) => o.text).join(' | '), 200)}`)
    } else if (field(e)) extra.push(e.value ? `valor: ${short(e.value)}` : 'vazio')
    for (const a of ['aria-checked', 'aria-selected', 'aria-expanded']) if (e.hasAttribute(a)) extra.push(`${a.slice(5)}=${e.getAttribute(a)}`)
    if (e.disabled || e.getAttribute('aria-disabled') === 'true') extra.push('desativado')
    if (field(e) && e.matches(':invalid')) extra.push('inválido')
    return `[${tc.els.push(e) - 1}] ${kind} "${name(e)}"${extra.length ? ` (${extra.join('; ')})` : ''}`
  }

  tc.snapshot = () => {
    tc.els = []
    const out = []
    let size = 0
    let cut = false
    const put = (s) => {
      if (!s) return
      if (size > MAX) return void (cut = true)
      size += s.length
      out.push(s)
    }
    function walk(node) {
      if (cut) return
      if (node.nodeType === 3) return put(short(node.data, 400))
      if (node.nodeType !== 1 || SKIP.has(node.tagName)) return
      const st = style(node)
      if (st.display === 'none' || node.getAttribute('aria-hidden') === 'true') return
      const box = node.getBoundingClientRect()
      const shown = st.visibility !== 'hidden' && box.width > 0 && box.height > 0
      if (node.tagName === 'IFRAME') {
        const body = node.contentDocument?.body
        if (body) walk(body)
        else if (shown) put(`(quadro de outro site: ${short(node.src)})`)
        return
      }
      if (shown && (node.matches(CLICK) || pointer(node))) {
        put(describe(node))
        if (!node.querySelector(CLICK)) return
      }
      if (node.tagName === 'IMG') return put(node.alt && shown ? `(imagem: ${short(node.alt)})` : '')
      if (/^H[1-6]$/.test(node.tagName) && !node.querySelector(CLICK)) {
        return put(shown ? `${'#'.repeat(+node.tagName[1])} ${short(node.innerText, 300)}` : '')
      }
      if (st.visibility === 'hidden' && !node.children.length) return
      if (node.shadowRoot) for (const c of node.shadowRoot.childNodes) walk(c)
      else for (const c of node.tagName === 'SLOT' && node.assignedNodes().length ? node.assignedNodes() : node.childNodes) walk(c)
    }
    if (document.body) walk(document.body)
    const s = document.scrollingElement ?? document.documentElement
    const more = Math.max(0, Math.round(s.scrollHeight - s.scrollTop - innerHeight))
    return `Título: ${document.title}\nTela: ${innerWidth}x${innerHeight}; rolagem: ${Math.round(s.scrollTop)} px${more ? `, faltam ${more} px abaixo` : ''}\n\n` +
      out.join('\n') + (cut ? '\n… (página longa, cortada; use browser_eval para ler uma parte)' : '')
  }

  const get = (ref) => {
    const e = tc.els[ref]
    if (!e?.isConnected) throw new Error(`o item [${ref}] não existe mais; peça browser_snapshot de novo`)
    return e
  }
  const flash = (e) => e.animate?.([{ outline: '3px solid #e11d2e', outlineOffset: '2px' }, { outline: '3px solid transparent', outlineOffset: '6px' }], 700)
  const center = (e) => e.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' })

  /** Meio do item, na janela do topo: soma os quadros por fora. */
  tc.point = (ref) => {
    const e = get(ref)
    if (e.disabled) throw new Error(`o item [${ref}] está desativado`)
    center(e)
    const r = e.getBoundingClientRect()
    if (!r.width || !r.height) throw new Error(`o item [${ref}] não está visível`)
    let x = r.left + r.width / 2
    let y = r.top + r.height / 2
    const top = e.getRootNode().elementFromPoint?.(x, y)
    const same = !top || e.contains(top) || top.contains(e) || [...(e.labels ?? [])].some((l) => l.contains(top))
    if (!same) throw new Error(`o item [${ref}] está coberto por <${top.tagName.toLowerCase()}> "${short(top.innerText, 60)}"; tire isso da frente antes`)
    for (let w = e.ownerDocument.defaultView; w !== window && w.frameElement; w = w.parent) {
      const f = w.frameElement.getBoundingClientRect()
      x += f.left + w.frameElement.clientLeft
      y += f.top + w.frameElement.clientTop
    }
    flash(e)
    return { x, y }
  }

  /** Prepara o campo. Devolve true se falta digitar; listas, datas e afins já saem preenchidos. */
  tc.fill = (ref, text, clear) => {
    const e = get(ref)
    if (e.disabled || e.readOnly) throw new Error(`o item [${ref}] não aceita texto`)
    center(e)
    flash(e)
    const say = () => {
      e.dispatchEvent(new Event('input', { bubbles: true }))
      e.dispatchEvent(new Event('change', { bubbles: true }))
    }
    if (e.tagName === 'SELECT') {
      const want = text.trim().toLowerCase()
      const o = [...e.options].find((o) => o.text.trim().toLowerCase() === want || o.value.toLowerCase() === want)
      if (!o) throw new Error(`"${text}" não está entre as opções: ${short([...e.options].map((x) => x.text).join(' | '), 300)}`)
      e.value = o.value
      say()
      return false
    }
    if (e.tagName === 'INPUT' && ['date', 'time', 'datetime-local', 'month', 'week', 'color', 'range'].includes(e.type)) {
      Object.getOwnPropertyDescriptor(e.ownerDocument.defaultView.HTMLInputElement.prototype, 'value').set.call(e, text)
      say()
      if (!e.value) throw new Error(`"${text}" não serve para um campo ${e.type}`)
      return false
    }
    if (e.tagName === 'INPUT' && ['checkbox', 'radio', 'file', 'submit', 'button', 'reset'].includes(e.type)) {
      throw new Error('este item não recebe texto; use browser_click ou browser_upload')
    }
    e.focus()
    if (e.select) {
      if (clear) e.select()
      else try { e.setSelectionRange(e.value.length, e.value.length) } catch { /* e-mail e número não têm cursor */ }
    } else if (e.isContentEditable) {
      const s = e.ownerDocument.getSelection()
      s.selectAllChildren(e)
      if (!clear) s.collapseToEnd()
    } else throw new Error(`o item [${ref}] não é um campo de texto`)
    return true
  }
  tc.node = get
  tc.scroll = (ref, dy) => {
    if (ref !== null) center(get(ref))
    else window.scrollBy({ top: dy, behavior: 'instant' })
    return Math.round((document.scrollingElement ?? document.documentElement).scrollTop)
  }
  tc.has = (text) => (document.body?.innerText ?? '').toLowerCase().includes(text.toLowerCase())
})()
