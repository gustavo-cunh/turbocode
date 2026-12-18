<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { app, type Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import { Chat, drafts } from '../stores/chat.svelte'
  import type { Answer, ChatItem, Choice, SessionInfo } from '../stores/types'
  import { attempt } from '../stores/ui.svelte'
  import DiffLines from '../ui/DiffLines.svelte'
  import Icon from '../ui/Icon.svelte'
  import Markdown from '../ui/Markdown.svelte'
  import ApprovalCard from './ApprovalCard.svelte'

  let { p, s, focused = false }: { p: Project; s: SessionInfo; focused?: boolean } = $props()
  // O painel é recriado a cada sessão e a cada início.
  // svelte-ignore state_referenced_locally
  const id = s.id
  const chat = new Chat(id)
  const agent = $derived(app.agent(s.agentId))
  const on = $derived(p.running(s))
  let text = $state(drafts[id] ?? '')
  let box: HTMLTextAreaElement | undefined = $state()
  let list: HTMLDivElement
  /** Acompanha o fim da conversa, até o usuário rolar para cima. */
  let follow = $state(true)
  let choice = $state(0)
  let dismissed = $state('')

  onMount(() => {
    void attempt(chat.open())
    return () => chat.close()
  })
  $effect(() => {
    drafts[id] = text
  })
  $effect(() => {
    if (focused && chat.loaded) box?.focus()
  })
  $effect(() => {
    void [chat.items.length, chat.items.at(-1)?.text, chat.items.at(-1)?.tool, chat.meta.approvals.length, chat.meta.busy]
    if (follow) void tick().then(() => list?.scrollTo({ top: list.scrollHeight }))
  })

  const commands = $derived.by((): Choice[] => {
    const m = /^\/(\S*)$/.exec(text)
    if (!m || text === dismissed) return []
    const q = m[1].toLowerCase()
    const hits = chat.commands.filter((c) => c.value.toLowerCase().includes(q))
    return hits.sort((a, b) => Number(b.value.startsWith(q)) - Number(a.value.startsWith(q))).slice(0, 8)
  })
  $effect(() => {
    void text
    choice = 0
  })

  async function send() {
    const message = text.trim()
    if (!message || !on) return
    text = ''
    follow = true
    if ((await attempt(api.chat.prompt(id, message).then(() => true))) !== true) text = message
  }

  function complete(c: Choice) {
    text = `/${c.value} `
    box?.focus()
  }

  function key(e: KeyboardEvent) {
    if (e.isComposing) return
    if (commands.length) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault()
        choice = (choice + (e.key === 'ArrowDown' ? 1 : commands.length - 1)) % commands.length
        return
      }
      if (e.key === 'Tab' || (e.key === 'Enter' && text !== `/${commands[choice].value}`)) {
        e.preventDefault()
        return complete(commands[choice])
      }
      if (e.key === 'Escape') {
        dismissed = text
        return
      }
    }
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault()
      void send()
    } else if (e.key === 'Escape' && chat.meta.busy) {
      void stop()
    }
  }

  const stop = () => attempt(api.chat.interrupt(id))
  const answer = (r: Answer) => void attempt(api.chat.answer(id, r))

  function openFile(path: string) {
    const m = /^(.*?)(?:(?::|#L)(\d+).*)?$/.exec(path.replace(/^file:\/\/\/?/, ''))!
    const root = p.ws.path.replaceAll('\\', '/').toLowerCase() + '/'
    const full = m[1].replaceAll('\\', '/')
    const rel = full.toLowerCase().startsWith(root) ? full.slice(root.length) : full.replace(/^\.\//, '')
    void p.openFile(rel, m[2] ? { line: Number(m[2]), column: 1 } : undefined)
  }

  const short = (path: string) => {
    const root = p.ws.path.toLowerCase() + '\\'
    return path.toLowerCase().startsWith(root) ? path.slice(root.length) : path
  }
  const firstLine = (t: string) => t.trimStart().split('\n', 1)[0]
  const last = (i: ChatItem) => i.id === chat.items.at(-1)?.id
  const fmt = (n: number) => (n >= 1000 ? `${Math.round(n / 1000)} mil` : String(n))
  const full = $derived(chat.meta.usage.size ? Math.round((chat.meta.usage.used / chat.meta.usage.size) * 100) : 0)
</script>

<div class="chat">
  <div class="list" bind:this={list} onscroll={({ currentTarget: l }) => (follow = l.scrollHeight - l.scrollTop - l.clientHeight < 60)}>
    <div class="col" role="log" aria-label="Conversa com {s.title}">
      {#if chat.loaded && !chat.items.length}
        <div class="hello">
          <span class="logo" style:color={agent?.color} aria-hidden="true">{agent?.icon}</span>
          <p>{on ? `O que o ${agent?.name ?? 'agente'} deve fazer em ${p.ws.name}?` : 'Nenhuma mensagem nesta sessão.'}</p>
        </div>
      {/if}
      {#each chat.items as item (item.id)}
        {#if item.kind === 'user'}
          <div class="user">{item.text}</div>
        {:else if item.kind === 'assistant'}
          <Markdown text={item.text} onfile={openFile} />
        {:else if item.kind === 'plan'}
          <div class="plan"><Markdown text={item.text} onfile={openFile} /></div>
        {:else if item.kind === 'thinking'}
          <details class="think">
            <summary><Icon name="chevron" size={13} />{last(item) && chat.meta.busy ? 'Pensando…' : 'Raciocínio'}<span class="ell muted">{firstLine(item.text)}</span></summary>
            <div class="body"><Markdown text={item.text} onfile={openFile} /></div>
          </details>
        {:else if item.tool}
          {@const t = item.tool}
          <details class="tool {t.status}" open={t.diffs.length > 0 && t.status === 'done'}>
            <summary>
              <Icon name="chevron" size={13} />
              <b>{t.name}</b>
              <span class="ell grow mono" title={t.title}>{firstLine(short(t.title))}</span>
              <span class="st">{t.status === 'running' ? 'Executando…' : t.status === 'failed' ? 'Falhou' : ''}</span>
            </summary>
            {#each t.diffs as d}<DiffLines d={{ ...d, path: short(d.path) }} onfile={openFile} />{/each}
            {#if !t.diffs.length && (t.title.includes('\n') || t.title.length > 90)}<pre class="cmd">{t.title}</pre>{/if}
            {#if t.output && !(t.diffs.length && t.status === 'done')}<pre>{t.output}</pre>{/if}
            {#if !t.output && !t.diffs.length}<p class="muted none">{t.status === 'running' ? 'Ainda sem saída.' : 'Sem saída.'}</p>{/if}
          </details>
        {:else}
          <div class="note" class:bad={item.kind === 'error'} role={item.kind === 'error' ? 'alert' : undefined}>
            {item.text}
            {#if item.kind === 'error' && last(item)}
              <button class="btn" onclick={() => p.setChat(s, false)}>Continuar no terminal</button>
            {/if}
          </div>
        {/if}
      {/each}
      {#if on && !chat.meta.approvals.length && (chat.meta.busy || (chat.loaded && !chat.meta.ready))}
        <p class="busy" role="status"><span class="dot working"></span>{chat.meta.busy ? 'Trabalhando…' : `Abrindo o ${agent?.name ?? 'agente'}…`}</p>
      {/if}
    </div>
  </div>

  {#if !follow}
    <button class="btn jump" onclick={() => (follow = true)}><Icon name="arrowdown" size={13} />Ir para o fim</button>
  {/if}

  <div class="foot">
    <div class="col">
      {#if chat.meta.approvals.length}
        <div class="asks">
          {#each chat.meta.approvals as a (a.id)}<ApprovalCard {a} {short} onanswer={answer} onfile={openFile} />{/each}
        </div>
      {/if}

      {#if !on}
        <div class="row ended" role="status">
          <span class="grow">{s.status === 'error' ? 'A sessão terminou com erro.' : 'Sessão parada.'}</span>
          <button class="btn" onclick={() => p.remove(s.id)}>Remover</button>
          <button class="btn primary" onclick={() => p.start(s.id, 'resume')}>Retomar conversa</button>
        </div>
      {:else}
        {#each chat.meta.queued as q, i}
          <div class="queued"><span class="ell grow">Na fila: {q}</span>
            <button class="ib" aria-label="Tirar da fila" title="Tirar da fila" onclick={() => attempt(api.chat.unqueue(id, i))}><Icon name="close" size={13} /></button></div>
        {/each}
        <div class="compose">
          {#if commands.length}
            <div class="cmds" role="listbox" aria-label="Comandos">
              {#each commands as c, i (c.value)}
                <button role="option" aria-selected={i === choice} class:sel={i === choice} onclick={() => complete(c)}>
                  <b>/{c.value}</b><span class="ell muted">{c.description}</span>
                </button>
              {/each}
            </div>
          {/if}
          <textarea bind:this={box} bind:value={text} rows="1" onkeydown={key} aria-label="Mensagem para {s.title}"
            placeholder={chat.meta.busy ? 'Escreva para enviar quando ele terminar' : 'Mensagem, ou / para comandos'}></textarea>
          <div class="row tools">
            {#each chat.meta.options as o (o.id)}
              <select aria-label={o.name} title={o.name} value={o.current}
                onchange={(e) => attempt(api.chat.option(id, o.id, e.currentTarget.value))}>
                {#each o.choices as c (c.value)}<option value={c.value} title={c.description}>{c.name}</option>{/each}
              </select>
            {/each}
            <span class="grow"></span>
            {#if full}<span class="muted use tnum" class:hot={full >= 80} title="{fmt(chat.meta.usage.used)} de {fmt(chat.meta.usage.size)} tokens de contexto">{full}% do contexto</span>{/if}
            {#if chat.meta.busy}
              <button class="btn round" aria-label="Interromper" title="Interromper (Esc)" onclick={stop}><Icon name="stop" size={15} /></button>
            {/if}
            <button class="btn primary round" aria-label="Enviar" title="Enviar (Enter)" disabled={!text.trim()} onclick={send}><Icon name="up" size={15} /></button>
          </div>
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .chat { flex: 1; min-height: 0; display: flex; flex-direction: column; position: relative; font-size: 13.5px; }
  .list { flex: 1; min-height: 60px; overflow: hidden auto; }
  .col { max-width: 780px; margin: 0 auto; padding: 18px 20px; display: flex; flex-direction: column; gap: 12px; }
  .col > :global(*) { min-width: 0; flex: none; }
  .hello { display: grid; justify-items: center; gap: 12px; margin-top: 14vh; text-align: center; font-size: 14.5px; color: var(--text-2); }
  .logo { width: 38px; height: 38px; display: grid; place-items: center; border: 1.5px solid currentColor; border-radius: var(--radius-card); background: var(--surface-1); font-family: var(--font-mono); font-weight: 700; }
  .user {
    align-self: flex-end; max-width: 85%; padding: 9px 13px; border-radius: var(--radius-card);
    background: var(--surface-2); border: 1px solid var(--border-strong);
    white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; line-height: 1.5;
  }
  .plan { padding: 12px 14px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface-1); }
  details { border-radius: var(--radius-control); }
  summary { display: flex; align-items: center; gap: 7px; min-height: 30px; list-style: none; color: var(--text-2); font-size: 12.5px; cursor: pointer; }
  summary:hover { color: var(--text); }
  summary > :global(svg) { flex: none; transition: transform 0.12s; }
  details[open] > summary > :global(svg) { transform: rotate(90deg); }
  .think .body { margin-left: 6px; padding-left: 14px; border-left: 2px solid var(--border-strong); color: var(--text-2); }
  .tool { border: 1px solid var(--border); border-radius: var(--radius-control); overflow: hidden; background: var(--surface-1); }
  .tool summary { padding: 0 11px; background: var(--surface-1); }
  .tool b { color: var(--text); font-weight: 600; flex: none; max-width: 45%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mono { font-family: var(--font-mono); font-size: 12px; }
  .tool .st { flex: none; font-family: var(--font-mono); font-size: 10.5px; text-transform: uppercase; letter-spacing: 0.08em; }
  .tool.running .st { color: var(--blood-400); }
  .tool.failed .st { color: var(--down); }
  .tool pre { margin: 0; padding: 9px 12px; max-height: 300px; overflow: auto; font: 12px/1.5 var(--font-mono); white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; background: var(--code-bg); border-top: 1px solid var(--border); }
  .tool pre.cmd { border-bottom: 1px solid var(--border); color: var(--text-2); }
  .none { padding: 8px 12px; font-size: 12px; }
  .note { color: var(--text-2); font-size: 12.5px; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
  .note.bad { color: var(--down); padding: 10px 12px; border: 1px solid var(--down-border); border-radius: var(--radius-control); background: var(--down-bg); }
  .note .btn { display: block; margin-top: 8px; color: var(--text); }
  .busy { display: flex; align-items: center; gap: 9px; color: var(--text-2); font-size: 12.5px; }
  .foot { flex: none; max-height: 80%; display: flex; }
  .foot .col { flex: 1; min-width: 0; padding-top: 0; padding-bottom: 14px; gap: 8px; }
  /* Só os pedidos rolam; o campo de texto fica sempre à vista. */
  .foot .asks { flex: 0 1 auto; min-height: 90px; overflow: auto; display: grid; gap: 8px; }
  .jump { position: absolute; right: 20px; bottom: 130px; display: flex; align-items: center; gap: 5px; box-shadow: var(--shadow-pop); }
  .ended { padding: 10px 12px; border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface-1); }
  .queued { display: flex; align-items: center; padding: 3px 4px 3px 12px; border: 1px dashed var(--border-strong); border-radius: var(--radius-control); color: var(--text-2); font-size: 12.5px; }
  .compose { position: relative; border: 1px solid var(--border-strong); border-radius: var(--radius-card); background: var(--surface-2); transition: border-color 140ms ease; }
  .compose:focus-within { border-color: var(--blood-500); }
  textarea { display: block; width: 100%; field-sizing: content; min-height: 42px; max-height: 240px; padding: 11px 13px 4px; resize: none; border: 0; outline: 0; background: none; line-height: 1.5; user-select: text; }
  textarea::placeholder { color: var(--text-3); }
  .tools { padding: 4px 8px 8px; flex-wrap: wrap; }
  select { max-width: 170px; padding: 3px 6px; border: 1px solid transparent; border-radius: 6px; background: var(--surface-2); color: var(--text-2); font-size: 12px; }
  select:hover { background: var(--surface-3); border-color: var(--border); color: var(--text); }
  .use { font-size: 11px; white-space: nowrap; }
  .use.hot { color: var(--warn); }
  .round { width: 30px; height: 28px; padding: 0; display: grid; place-items: center; }
  .cmds { position: absolute; left: 0; right: 0; bottom: calc(100% + 6px); padding: 4px; border: 1px solid var(--border-strong); border-radius: var(--radius-card); background: var(--surface-2); box-shadow: var(--shadow-pop); z-index: 5; }
  .cmds button { display: flex; gap: 10px; width: 100%; padding: 6px 9px; border-radius: 6px; text-align: left; }
  .cmds b { flex: none; font-family: var(--font-mono); font-size: 12px; font-weight: 600; color: var(--blood-400); }
  .cmds .sel, .cmds button:hover { background: var(--surface-3); }
</style>
