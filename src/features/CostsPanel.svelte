<script lang="ts">
  import { app, type Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import type { AccountUsage, ProfileLimit, UsageSummary } from '../stores/types'
  import { attempt, confirm, toast, ui } from '../stores/ui.svelte'
  import { poll } from '../stores/timing'
  import Icon from '../ui/Icon.svelte'

  let { p }: { p: Project } = $props()

  let period = $state(30)
  let tab = $state<'account' | 'agent' | 'project'>('account')
  let summary = $state<UsageSummary | null>(null)
  let loading = $state(true)
  let editing = $state<{ agentId: string; profileId: string; tokenLimit: string; costLimitUsd: string; warnPct: string } | null>(null)

  async function load() {
    loading = true
    const r = await attempt(api.usageSummary(period))
    if (r) summary = r
    loading = false
  }

  $effect(() => {
    void period
    void load()
    return poll(load, 10_000)
  })

  const fmtTok = (n: number) =>
    n >= 1_000_000 ? `${(n / 1_000_000).toFixed(2)}M` : n >= 1_000 ? `${(n / 1_000).toFixed(1)}k` : String(n)
  const fmtUsd = (n: number) => `$${n.toFixed(n >= 1 ? 2 : 4)}`
  const agentName = (id: string) => app.agent(id)?.name ?? id
  const profileName = (id: string) => app.profile(id).name
  const projectName = (id: string) => app.projects.find((x) => x.ws.id === id)?.ws.name ?? id.slice(0, 8)

  function openLimit(agentId: string, profileId: string, cur?: ProfileLimit | null) {
    editing = {
      agentId,
      profileId,
      tokenLimit: cur?.tokenLimit ? String(cur.tokenLimit) : '',
      costLimitUsd: cur?.costLimitUsd ? String(cur.costLimitUsd) : '',
      warnPct: String(cur?.warnPct ?? 80),
    }
  }

  async function saveLimit(e: SubmitEvent) {
    e.preventDefault()
    if (!editing) return
    const limit: ProfileLimit = {
      agentId: editing.agentId,
      profileId: editing.profileId,
      tokenLimit: Math.max(0, Math.round(Number(editing.tokenLimit) || 0)),
      costLimitUsd: Math.max(0, Number(editing.costLimitUsd) || 0),
      warnPct: Math.min(100, Math.max(10, Math.round(Number(editing.warnPct) || 80))),
    }
    await attempt(api.setProfileLimit(limit))
    editing = null
    toast('Limite atualizado.')
    await load()
  }

  function pctOf(a: AccountUsage): { pct: number; warn: number } | null {
    const l = a.limit
    if (!l || (!l.tokenLimit && !l.costLimitUsd)) return null
    const tok = l.tokenLimit ? ((a.inputTokens + a.outputTokens) / l.tokenLimit) * 100 : 0
    const cost = l.costLimitUsd ? (a.costUsd / l.costLimitUsd) * 100 : 0
    return { pct: Math.min(100, Math.round(Math.max(tok, cost))), warn: l.warnPct }
  }

  async function resetLog() {
    if (!(await confirm('Zerar histórico de uso?', 'Os contadores de tokens e custos registrados serão limpos. Os limites configurados permanecem.', 'Zerar', true))) return
    await attempt(api.clearUsageLog())
    await load()
  }
</script>

<div class="panel-head">
  <span class="grow">Custos e limites</span>
  <button class="ib" aria-label="Atualizar" title="Atualizar" onclick={load}><Icon name="refresh" size={14} /></button>
  <button class="ib" aria-label="Zerar histórico" title="Zerar histórico" onclick={resetLog}><Icon name="trash" size={14} /></button>
</div>

<div class="periods">
  {#each [[1, '24h'], [7, '7d'], [30, '30d'], [0, 'Tudo']] as [days, label]}
    <button class="ptab tnum" class:on={period === days} onclick={() => (period = Number(days))}>{label}</button>
  {/each}
</div>

<div class="scroll body">
  {#if summary}
    <div class="kpis">
      <section class="mgk-card mgk-ticks kpi">
        <span class="mgk-tick-tr" aria-hidden="true"></span>
        <span class="mgk-tick-bl" aria-hidden="true"></span>
        <div class="kicker">Tokens</div>
        <div class="val tnum">{fmtTok(summary.totalInput + summary.totalOutput)}</div>
        <div class="sub tnum">{fmtTok(summary.totalInput)} lidos · {fmtTok(summary.totalOutput)} escritos</div>
      </section>
      <section class="mgk-card mgk-ticks kpi">
        <span class="mgk-tick-tr" aria-hidden="true"></span>
        <span class="mgk-tick-bl" aria-hidden="true"></span>
        <div class="kicker">Gasto estimado</div>
        <div class="val tnum">{fmtUsd(summary.totalCostUsd)}</div>
        <div class="sub tnum">{summary.alerts.length} {summary.alerts.length === 1 ? 'alerta' : 'alertas'}</div>
      </section>
    </div>

    <p class="muted note">
      Só conta o chat. Quando a CLI informa o gasto, usamos o valor dela. Nas outras, é uma média que não considera o
      modelo: serve só de ordem de grandeza. Em planos por assinatura, não é o que você paga.
    </p>

    {#each summary.alerts as al}
      <div class="alert" role="alert">
        <div class="row">
          <span class="pill {al.pct >= 100 ? 'down' : 'warn'} tnum">{al.pct}% do limite</span>
          <strong class="ell">{agentName(al.agentId)} · {profileName(al.profileId)}</strong>
        </div>
        <p class="muted msg">Esta conta está próxima do limite de {al.kind === 'cost' ? 'gasto' : 'tokens'}.</p>
        <div class="row">
          {#if al.suggestedProfileId}
            <button class="btn primary" onclick={() => app.chooseProfile(p, al.agentId, al.suggestedProfileId!)}>
              Trocar para {profileName(al.suggestedProfileId)}
            </button>
          {:else}
            <button class="btn" onclick={() => (ui.agentDialog = al.agentId)}>Criar outro perfil…</button>
          {/if}
        </div>
      </div>
    {/each}

    <div class="subtabs" role="tablist">
      <button role="tab" aria-selected={tab === 'account'} class:on={tab === 'account'} onclick={() => (tab = 'account')}>Contas</button>
      <button role="tab" aria-selected={tab === 'agent'} class:on={tab === 'agent'} onclick={() => (tab = 'agent')}>Agentes</button>
      <button role="tab" aria-selected={tab === 'project'} class:on={tab === 'project'} onclick={() => (tab = 'project')}>Projetos</button>
    </div>

    {#if editing}
      <form class="mgk-card lim-form" onsubmit={saveLimit}>
        <div class="kicker">Limite · {agentName(editing.agentId)} ({profileName(editing.profileId)})</div>
        <label>
          <span class="muted">Limite de tokens (0 = sem limite)</span>
          <input class="field tnum" type="number" min="0" step="10000" bind:value={editing.tokenLimit} placeholder="Ex: 5000000" />
        </label>
        <label>
          <span class="muted">Limite de gasto USD (0 = sem limite)</span>
          <input class="field tnum" type="number" min="0" step="0.5" bind:value={editing.costLimitUsd} placeholder="Ex: 20.00" />
        </label>
        <label>
          <span class="muted">Avisar em (%)</span>
          <input class="field tnum" type="number" min="10" max="100" bind:value={editing.warnPct} />
        </label>
        <div class="row end">
          <button type="button" class="btn" onclick={() => (editing = null)}>Cancelar</button>
          <button type="submit" class="btn primary">Salvar limite</button>
        </div>
      </form>
    {/if}

    {#if tab === 'account'}
      {#each summary.byAccount as a}
        {@const bar = pctOf(a)}
        <div class="mgk-card entry">
          <div class="row">
            <strong class="ell grow">{agentName(a.agentId)} <span class="muted">/ {profileName(a.profileId)}</span></strong>
            <span class="tnum cost">{fmtUsd(a.costUsd)}</span>
          </div>
          <div class="row meta">
            <span class="tnum muted">{fmtTok(a.inputTokens + a.outputTokens)} tokens</span>
            <span class="grow"></span>
            <button class="tiny" onclick={() => openLimit(a.agentId, a.profileId, a.limit)}>
              {a.limit ? 'Editar limite' : 'Definir limite'}
            </button>
          </div>
          {#if bar}
            <div class="bar-track">
              <div class="bar-fill" class:warn={bar.pct >= bar.warn && bar.pct < 100} class:down={bar.pct >= 100} style:width="{bar.pct}%"></div>
            </div>
          {/if}
        </div>
      {:else}
        <p class="empty">Nenhum uso registrado neste período. O painel acompanha automaticamente as sessões de chat dos agentes.</p>
      {/each}

      <div class="kicker sec-title">Configurar limite por perfil</div>
      {#each app.agents as ag}
        {#each app.profilesOf(ag.id) as pr}
          {@const existing = summary.limits.find((l) => l.agentId === ag.id && l.profileId === pr.id)}
          <div class="prof-row">
            <span class="sw" style:background={pr.color}></span>
            <span class="ell grow">{ag.name} · <span class="muted">{pr.name}</span></span>
            <button class="tiny tnum" onclick={() => openLimit(ag.id, pr.id, existing)}>
              {#if existing}
                {existing.costLimitUsd ? fmtUsd(existing.costLimitUsd) : fmtTok(existing.tokenLimit)}
              {:else}
                + Limite
              {/if}
            </button>
          </div>
        {/each}
      {/each}
    {:else if tab === 'agent'}
      {#each summary.byAgent as b}
        <div class="mgk-card entry">
          <div class="row">
            <strong class="ell grow">{agentName(b.id)}</strong>
            <span class="tnum cost">{fmtUsd(b.costUsd)}</span>
          </div>
          <div class="sub tnum">{fmtTok(b.inputTokens)} lidos · {fmtTok(b.outputTokens)} escritos</div>
        </div>
      {:else}
        <p class="empty">Sem uso registrado por agente.</p>
      {/each}
    {:else}
      {#each summary.byProject as b}
        <div class="mgk-card entry">
          <div class="row">
            <strong class="ell grow">{projectName(b.id)}</strong>
            <span class="tnum cost">{fmtUsd(b.costUsd)}</span>
          </div>
          <div class="sub tnum">{fmtTok(b.inputTokens + b.outputTokens)} tokens</div>
        </div>
      {:else}
        <p class="empty">Sem uso registrado por projeto.</p>
      {/each}
    {/if}
  {:else if loading}
    <p class="empty">Carregando uso…</p>
  {/if}
</div>

<style>
  .periods { display: flex; gap: 4px; padding: 8px 10px; border-bottom: 1px solid var(--border); }
  .ptab {
    flex: 1; padding: 4px 6px; border-radius: var(--radius-control); border: 1px solid var(--border);
    background: var(--surface-1); color: var(--text-3); font-size: 11px; text-align: center;
    transition: all 120ms ease;
  }
  .ptab:hover { color: var(--text); border-color: var(--border-strong); }
  .ptab.on { background: var(--blood-900); border-color: color-mix(in srgb, var(--blood-500) 60%, transparent); color: var(--text); }
  .body { padding: 10px; display: flex; flex-direction: column; gap: 8px; }
  .note { margin: 0; font-size: 11.5px; line-height: 1.5; }
  .kpis { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .kpi { padding: 10px; }
  .val { margin-top: 3px; font-size: 17px; font-weight: 700; letter-spacing: -0.02em; color: var(--text); }
  .sub { margin-top: 2px; font-size: 11px; color: var(--text-3); }
  .alert {
    padding: 10px; border-radius: var(--radius-card);
    border: 1px solid var(--warn-border); background: var(--warn-bg);
    display: grid; gap: 6px;
  }
  .alert .msg { font-size: 12px; color: var(--text-2); }
  .subtabs { display: flex; gap: 4px; margin-top: 2px; }
  .subtabs button {
    flex: 1; padding: 5px 6px; border-radius: var(--radius-control); border: 1px solid var(--border);
    background: var(--surface-2); font-family: var(--font-mono); font-size: 10.5px; text-transform: uppercase;
    letter-spacing: 0.06em; color: var(--text-3);
  }
  .subtabs button.on { background: var(--blood-900); border-color: color-mix(in srgb, var(--blood-500) 60%, transparent); color: var(--text); }
  .entry { padding: 9px 10px; display: grid; gap: 4px; }
  .cost { font-size: 12.5px; font-weight: 600; color: var(--text); }
  .meta { font-size: 11.5px; }
  .tiny {
    padding: 2px 7px; border-radius: 6px; border: 1px solid var(--border-strong);
    background: var(--surface-2); color: var(--text-2); font-size: 11px;
  }
  .tiny:hover { background: var(--surface-3); color: var(--text); }
  .bar-track { height: 4px; border-radius: 999px; background: var(--surface-3); overflow: hidden; margin-top: 2px; }
  .bar-fill { height: 100%; background: var(--ok); transition: width 200ms ease; }
  .bar-fill.warn { background: var(--warn); }
  .bar-fill.down { background: var(--down); }
  .lim-form { padding: 10px; display: grid; gap: 8px; border-color: var(--blood-500); }
  .lim-form label { display: grid; gap: 4px; font-size: 12px; }
  .end { justify-content: flex-end; }
  .sec-title { margin-top: 8px; padding: 0 2px; }
  .prof-row { display: flex; align-items: center; gap: 7px; padding: 5px 4px; border-bottom: 1px solid var(--border); font-size: 12px; }
  .sw { width: 7px; height: 7px; border-radius: 50%; flex: none; }
</style>
