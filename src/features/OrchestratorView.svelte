<script lang="ts">
  import { app, type Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import { attempt, confirm, toast } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'
  import StatusDot from '../ui/StatusDot.svelte'

  let { p }: { p: Project } = $props()

  const installed = $derived(app.agents.filter((a) => app.detected[a.id]?.path))
  const sessions = $derived(p.agentSessions)
  const running = $derived(sessions.filter((s) => p.running(s)))

  let picked = $state<string[]>([])
  let task = $state('')
  let customTitle = $state('')
  let openInGrid = $state(true)
  let launching = $state(false)

  $effect(() => {
    if (!picked.length && installed.length) picked = [installed[0].id]
  })

  function togglePick(id: string) {
    picked = picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id]
  }

  async function dispatchBatch(e: SubmitEvent) {
    e.preventDefault()
    if (!picked.length || launching) return
    launching = true
    const promptText = task.trim()
    const titleBase = customTitle.trim()
    let count = 0
    try {
      for (const agentId of picked) {
        const s = await p.create(agentId, { title: titleBase || undefined, beside: openInGrid })
        if (!s) continue
        count += 1
        if (promptText) {
          setTimeout(() => {
            if (s.chat) void api.chat.prompt(s.id, promptText).catch(() => {})
            else void api.sessionInput(s.id, promptText + '\r').catch(() => {})
          }, 600)
        }
      }
      if (count > 0) {
        task = ''
        customTitle = ''
        toast(`${count} ${count === 1 ? 'agente disparado' : 'agentes disparados'}.`)
      }
    } finally {
      launching = false
    }
  }

  async function stopAll() {
    if (!running.length) return
    if (!(await confirm(`Parar ${running.length} agentes?`, 'Todas as execuções em andamento neste projeto serão interrompidas.', 'Parar todos', true))) return
    for (const s of running) await attempt(api.stopSession(s.id))
    toast('Todos os agentes foram parados.')
  }

  const time = (ms: number) => new Date(ms).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit', second: '2-digit' })
  const statusLabel: Record<string, string> = {
    idle: 'Ocioso', working: 'Trabalhando', awaiting: 'Aguardando você', error: 'Erro', exited: 'Encerrado',
  }
</script>

<div class="scroll orch">
  <form class="mgk-card mgk-ticks launcher" onsubmit={dispatchBatch}>
    <span class="mgk-tick-tr" aria-hidden="true"></span>
    <span class="mgk-tick-bl" aria-hidden="true"></span>
    <div class="row">
      <span class="kicker grow">DISPARAR AGENTES EM PARALELO</span>
      <span class="pill tnum">{picked.length} sel.</span>
    </div>
    <div class="chips">
      {#each installed as a (a.id)}
        <button type="button" class="ag-chip" class:on={picked.includes(a.id)} onclick={() => togglePick(a.id)}>
          <span class="sw" style:background={a.color}></span>
          <span>{a.name}</span>
        </button>
      {:else}
        <p class="muted small">Nenhuma CLI de agente instalada detectada.</p>
      {/each}
    </div>
    <input class="field" bind:value={customTitle} placeholder="Nome da sessão (opcional, ex: Revisor, Backend)" />
    <textarea class="field" rows="3" bind:value={task} placeholder="Tarefa inicial para disparar aos agentes selecionados (opcional)..."></textarea>
    <div class="row">
      <label class="chk grow"><input type="checkbox" bind:checked={openInGrid} /> Abrir em panes visíveis no grid</label>
      <button type="submit" class="btn primary" disabled={launching || !picked.length}>
        <Icon name="play" size={13} />
        {launching ? 'Disparando…' : picked.length > 1 ? `Disparar ${picked.length} agentes` : 'Disparar agente'}
      </button>
    </div>
  </form>

  <div class="row sec-head">
    <span class="kicker grow">SESSÕES ATIVAS ({running.length}/{sessions.length})</span>
    {#if running.length}
      <button class="btn danger tiny" onclick={stopAll}>Parar todos</button>
    {/if}
  </div>

  <div class="cards">
    {#each sessions as s (s.id)}
      {@const a = app.agent(s.agentId)}
      {@const prof = app.profile(s.profileId)}
      <div class="mgk-card sess">
        <div class="row">
          <StatusDot status={s.status} />
          <button class="sname ell grow" onclick={() => p.openAgent(s.id)}>{s.title}</button>
          <span class="pill" class:ok={s.status === 'working'} class:warn={s.status === 'awaiting'} class:down={s.status === 'error'}>
            {statusLabel[s.status] ?? s.status}
          </span>
        </div>
        <div class="row meta">
          <span class="small muted">{a?.name ?? s.agentId}</span>
          {#if a && app.multiAccount(a)}
            <span class="badge ell" style:--c={prof.color}>{prof.name}</span>
          {/if}
          <span class="grow"></span>
          <button class="ib" title="Abrir no painel direito" onclick={() => p.openAgent(s.id)}><Icon name="chat" size={13} /></button>
          <button class="ib" title="Abrir dividido no centro" onclick={() => p.show({ kind: 'session', id: s.id }, true)}><Icon name="split" size={13} /></button>
          {#if p.running(s)}
            <button class="ib" title="Parar" onclick={() => attempt(api.stopSession(s.id))}><Icon name="stop" size={13} /></button>
          {:else}
            <button class="ib" title="Retomar" onclick={() => p.start(s.id, 'resume')}><Icon name="play" size={13} /></button>
          {/if}
          <button class="ib" title="Remover" onclick={() => p.remove(s.id)}><Icon name="trash" size={13} /></button>
        </div>
      </div>
    {:else}
      <p class="empty">Nenhum agente iniciado neste projeto. Use o disparador acima ou peça a uma IA para chamar <code>spawn_agent</code>.</p>
    {/each}
  </div>

  <div class="row sec-head">
    <span class="kicker grow">DELEGAÇÕES ENTRE AGENTES (MCP)</span>
    <span class="tnum small muted">{p.bus.length}</span>
  </div>
  <div class="mgk-card feed">
    {#each [...p.bus].reverse().slice(0, 12) as e (e.id)}
      <div class="fitem">
        <div class="row">
          <time class="tnum">{time(e.at)}</time>
          <strong>{e.from}</strong>
          <span class="muted">→</span>
          <strong>{e.to}</strong>
        </div>
        <p class="muted small ell2">{e.text}</p>
      </div>
    {:else}
      <p class="empty">Nenhuma delegação registrada ainda. As IAs podem usar <code>spawn_agent</code> e <code>send_to_agent</code> automaticamente.</p>
    {/each}
  </div>
</div>

<style>
  .orch { padding: 10px; display: flex; flex-direction: column; gap: 10px; }
  .launcher { padding: 10px; display: grid; gap: 8px; }
  .launcher textarea { resize: vertical; font-size: 12.5px; }
  .chips { display: flex; flex-wrap: wrap; gap: 5px; }
  .ag-chip {
    display: inline-flex; align-items: center; gap: 6px; padding: 4px 9px; border-radius: 999px;
    border: 1px solid var(--border-strong); background: var(--surface-2); font-size: 12px; color: var(--text-2);
    transition: all 120ms ease;
  }
  .ag-chip:hover { color: var(--text); background: var(--surface-3); }
  .ag-chip.on { background: var(--blood-900); border-color: color-mix(in srgb, var(--blood-500) 65%, transparent); color: var(--text); }
  .sw { width: 7px; height: 7px; border-radius: 50%; flex: none; }
  .chk { display: flex; align-items: center; gap: 6px; font-size: 11.5px; color: var(--text-2); }
  .chk input { accent-color: var(--blood-500); }
  .end { justify-content: flex-end; }
  .sec-head { margin-top: 4px; padding: 0 2px; }
  .tiny { padding: 3px 8px; font-size: 11px; }
  .cards { display: grid; gap: 6px; }
  .sess { padding: 8px 10px; display: grid; gap: 5px; }
  .sname { text-align: left; font-weight: 600; font-size: 13px; color: var(--text); }
  .sname:hover { color: var(--blood-400); }
  .meta { gap: 5px; }
  .small { font-size: 11.5px; }
  .feed { overflow: hidden; }
  .fitem { padding: 7px 10px; border-bottom: 1px solid var(--border); display: grid; gap: 2px; font-size: 12px; }
  .fitem:last-child { border-bottom: 0; }
  time { font-size: 10.5px; color: var(--text-3); }
  .ell2 { display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  code { font-family: var(--font-mono); font-size: 11.5px; color: var(--blood-400); }
</style>
