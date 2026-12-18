<script lang="ts">
  import { app, type Project } from '../stores/app.svelte'
  import { openMenu, prompt, attempt, ui, type MenuItem } from '../stores/ui.svelte'
  import { api } from '../stores/api'
  import type { AgentDef, SessionInfo } from '../stores/types'
  import Icon from '../ui/Icon.svelte'
  import StatusDot from '../ui/StatusDot.svelte'

  let { p }: { p: Project } = $props()

  const missing = (a: AgentDef) => !app.detecting && !app.detected[a.id]?.path
  const agents = $derived([...app.agents].sort((a, b) => Number(missing(a)) - Number(missing(b))))

  function accounts(e: MouseEvent, a: AgentDef) {
    const now = app.activeProfile(a.id, p.ws.id)
    const scoped = `${a.id}:${p.ws.id}` in app.active
    openMenu(e, [
      ...app.profilesOf(a.id).map((x): MenuItem => ({
        label: x.name, color: x.color, checked: x.id === now, run: () => app.chooseProfile(p, a.id, x.id),
      })),
      { separator: true },
      { label: 'Conta própria neste projeto', checked: scoped, run: () => app.toggleProjectProfile(p, a.id) },
      { label: 'Gerenciar contas…', run: () => (ui.agentDialog = a.id) },
    ])
  }

  function newMenu(e: MouseEvent, a: AgentDef) {
    const items: MenuItem[] = [{ label: 'Nova sessão ao lado', run: () => p.create(a.id, { beside: true }) }]
    if (app.multiAccount(a) && app.profilesOf(a.id).length > 1) {
      items.push({ separator: true })
      for (const x of app.profilesOf(a.id))
        items.push({ label: `Nova com ${x.name}`, color: x.color, run: () => p.create(a.id, { profileId: x.id, beside: true }) })
    }
    items.push({ separator: true })
    if (a.chat) items.push({ label: 'Nova como chat', run: () => p.create(a.id, { chat: true }) })
    for (const s of app.shells.filter((s) => s.available))
      items.push({ label: `${a.chat ? 'Nova no terminal, em' : 'Nova em'} ${s.name}`, run: () => p.create(a.id, { shell: s.id, chat: false }) })
    items.push({ separator: true }, { label: `Configurar ${a.name}…`, run: () => (ui.agentDialog = a.id) })
    openMenu(e, items)
  }

  async function rename(s: SessionInfo) {
    const title = await prompt('Nome da sessão', s.title)
    if (title && (await attempt(api.renameSession(s.id, title).then(() => true)))) s.title = title
  }

  function sessionMenu(e: MouseEvent, s: SessionInfo) {
    const on = p.running(s)
    openMenu(e, [
      { label: 'Abrir ao lado', run: () => p.show({ kind: 'session', id: s.id }, true) },
      { label: 'Renomear…', run: () => rename(s) },
      on
        ? { label: 'Parar', run: () => attempt(api.stopSession(s.id)) }
        : { label: 'Retomar', run: () => { p.show({ kind: 'session', id: s.id }); void p.start(s.id, 'resume') } },
      { separator: true },
      { label: 'Encerrar e remover', danger: true, run: () => p.remove(s.id) },
    ])
  }
  const visible = (id: string) =>
    (p.aiDock.open && p.aiDock.mode === 'session' && p.aiDock.sessionId === id) ||
    p.panes.some((x) => x.kind === 'session' && x.id === id)
</script>

<div class="panel-head">
  <span class="grow">Agentes</span>
  <button class="ib" aria-label="Verificar instalações de novo" title="Verificar instalações de novo" onclick={() => app.detect()}>
    <Icon name="refresh" size={15} />
  </button>
</div>
<div class="scroll">
  {#each agents as a (a.id)}
    {@const prof = app.profile(app.activeProfile(a.id, p.ws.id))}
    {@const upd = app.cliUpdates.find((u) => u.agentId === a.id && u.hasUpdate)}
    <section class:off={missing(a)}>
      <div class="agent">
        <span class="logo" style:color={a.color} aria-hidden="true">{a.icon}</span>
        <button class="name ell" title={app.detected[a.id]?.version ?? ''} onclick={() => (ui.agentDialog = a.id)}>{a.name}</button>
        {#if upd}
          <button class="pill warn upd-pill tnum" title="Nova versão v{upd.latest} disponível" onclick={() => (app.updatesDialog = true)}>↑ v{upd.latest}</button>
        {/if}
        {#if missing(a)}
          <button class="btn small" onclick={() => (ui.agentDialog = a.id)}>Instalar</button>
        {:else}
          {#if app.multiAccount(a)}
            <button class="acct" title="Conta usada nas próximas sessões" onclick={(e) => accounts(e, a)}>
              <span class="sw" style:background={prof.color}></span>
              <span class="ell">{prof.name}</span><Icon name="down" size={12} />
            </button>
          {:else}
            <button class="acct solo" title={a.profile.note} onclick={() => (ui.agentDialog = a.id)}>Conta única</button>
          {/if}
          <button class="ib" aria-label="Nova sessão de {a.name}" title="Nova sessão (botão direito: opções)"
            onclick={() => p.create(a.id)} oncontextmenu={(e) => newMenu(e, a)}><Icon name="plus" /></button>
        {/if}
      </div>
      {#each p.sessions.filter((s) => s.agentId === a.id) as s (s.id)}
        {@const sp = app.profile(s.profileId)}
        <div class="item" class:sel={visible(s.id)} role="presentation" oncontextmenu={(e) => sessionMenu(e, s)}>
          <button class="open" onclick={(e) => (e.ctrlKey ? p.show({ kind: 'session', id: s.id }, true) : p.openAgent(s.id))} ondblclick={() => rename(s)}>
            <StatusDot status={s.status} />
            <span class="ell grow">{s.title}</span>
            {#if app.multiAccount(a)}<span class="badge ell" style:--c={sp.color}>{sp.name}</span>{/if}
          </button>
          <button class="ib act" aria-label="Abrir {s.title} ao lado" title="Abrir ao lado" onclick={() => p.show({ kind: 'session', id: s.id }, true)}>
            <Icon name="split" size={14} />
          </button>
          <button class="ib act" aria-label="Encerrar {s.title}" title="Encerrar e remover" onclick={() => p.remove(s.id)}>
            <Icon name="close" size={13} />
          </button>
        </div>
      {/each}
    </section>
  {/each}
</div>

<style>
  section { padding: 5px 0 8px; }
  section + section { border-top: 1px solid var(--border); padding-top: 8px; }
  .off .logo, .off .name { opacity: 0.45; }
  .agent { display: flex; align-items: center; gap: 6px; height: 32px; padding: 0 8px 0 12px; }
  .logo {
    width: 22px; height: 22px; display: grid; place-items: center;
    border-radius: 6px; border: 1.5px solid currentColor; background: var(--surface-2);
    font-family: var(--font-mono); font-weight: 700; font-size: 11px; flex: none;
  }
  .name { flex: 1; text-align: left; font-weight: 600; font-size: 13px; letter-spacing: -0.01em; padding: 2px; }
  .small { padding: 3px 9px; font-size: 11px; }
  .upd-pill { padding: 1px 6px; font-size: 9.5px; flex: none; cursor: pointer; }
  .acct {
    display: flex; align-items: center; gap: 5px; max-width: 130px; padding: 2px 7px;
    border: 1px solid var(--border-strong); border-radius: 999px; background: var(--surface-2);
    font-size: 11.5px; color: var(--text-2); transition: background-color 120ms ease, color 120ms ease;
  }
  .acct:hover { background: var(--surface-3); color: var(--text); }
  .acct.solo { border-color: transparent; background: transparent; color: var(--text-3); }
  .sw { width: 7px; height: 7px; border-radius: 50%; flex: none; }
  .item { padding-left: 20px; }
  .open { flex: 1; min-width: 0; height: 100%; display: flex; align-items: center; gap: 8px; text-align: left; }
  :global(.badge) {
    max-width: 100px; flex: none; padding: 1px 7px; border-radius: 999px;
    font-family: var(--font-mono); font-size: 10px; line-height: 16px; letter-spacing: 0.04em;
    color: var(--c); border: 1px solid color-mix(in srgb, var(--c) 45%, transparent);
    background: color-mix(in srgb, var(--c) 10%, transparent);
  }
</style>