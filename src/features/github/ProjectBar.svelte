<script lang="ts">
  // Barra fixa: conta · projeto · linha de trabalho · situação, e o próximo passo.
  import { untrack } from 'svelte'
  import { app, type Project } from '../../stores/app.svelte'
  import { gh } from '../../stores/github.svelte'
  import { mode, situation, tip, w, type Word } from '../../stores/text.svelte'
  import { openMenu, type MenuItem } from '../../stores/ui.svelte'
  import { lineMenu, next } from './actions'
  import Avatar from './Avatar.svelte'
  import Icon from '../../ui/Icon.svelte'

  function addPaneMenu(e: MouseEvent) {
    const installed = app.agents.filter((a) => app.detected[a.id]?.path)
    const items: MenuItem[] = [
      ...installed.map((a) => ({
        label: `Agente no Grid: ${a.name}`,
        color: a.color,
        run: () => void p.create(a.id, { beside: true }),
      })),
      ...(installed.length ? [{ separator: true } as MenuItem] : []),
      { label: 'Browser / Preview LIVE', run: () => p.openPreview() },
      { label: 'Squad em Paralelo (Orquestrador)', run: () => { p.aiDock.open = true; p.aiDock.mode = 'orchestrator' } },
      { label: 'Terminal', run: () => void p.toggleTerminal() },
    ]
    openMenu(e, items)
  }

  let { p }: { p: Project } = $props()
  const g = $derived(p.git)
  const s = $derived(g && situation(g))
  const account = $derived(gh.accounts.find((a) => a.id === g?.account))
  const tips: Partial<Record<string, Word>> = { save: 'save', update: 'update', send: 'send', check: 'check', publish: 'publish' }

  // Acompanha o que os agentes mudam enquanto a aba está visível; com a janela em segundo plano, mais devagar.
  $effect(() => {
    void p.refreshGit()
    let n = 0
    const t = setInterval(() => {
      if (!p.busy && (document.hasFocus() || ++n % 5 === 0)) void p.refreshGit()
    }, 3000)
    return () => clearInterval(t)
  })

  // Novidades do GitHub, em silêncio: sem internet ou com a sessão vencida, o aviso fica para quando o usuário agir.
  const watched = $derived(!!g?.hasRemote && !!g.account)
  $effect(() => {
    if (!watched) return
    const look = () => untrack(() => !p.busy && void p.fs.gh.fetch().then(() => p.refreshGit(), () => {}))
    look()
    const t = setInterval(look, 5 * 60_000)
    return () => clearInterval(t)
  })

  // Projeto do GitHub aberto pela primeira vez: pergunta a conta uma única vez.
  let asked = false
  $effect(() => {
    if (asked || !g?.slug || g.accountAsked || !gh.accounts.length || gh.modal) return
    asked = true
    untrack(() => void gh.chooseAccount(p))
  })
</script>

<div class="bar">
  <button class="part" title="Conta usada neste projeto" onclick={() => gh.chooseAccount(p)}>
    {#if account}<Avatar a={account} size={18} /><span class="ell">{account.nick}</span>
    {:else}<Icon name="person" size={15} /><span class="muted">{g?.accountAsked ? 'Conta do computador' : 'Sem conta'}</span>{/if}
  </button>
  <span class="sep">·</span>
  <span class="ell name" title={g?.slug ?? p.ws.path}>{g?.slug ?? p.ws.name}</span>
  {#if g?.isRepo}
    <span class="sep">·</span>
    <button class="part" title={mode.advanced ? w('line') : `${w('line')} (${tip('line').toLowerCase()})`} onclick={(e) => lineMenu(e, p)}>
      <Icon name="git" size={14} /><span class="ell">{g.line || 'versão antiga'}</span><Icon name="down" size={11} />
    </button>
  {/if}
  <span class="grow"></span>
  {#if p.gitError.startsWith('@NO_GIT')}
    <span class="muted">Falta instalar o Git</span>
    <button class="btn primary" onclick={() => gh.installGit().then(() => p.refreshGit())}>Instalar o Git</button>
  {:else if s}
    <span class="ell" class:muted={!s.due} role="status">{s.text}</span>
    <button class="btn main" class:primary={s.due} disabled={!!p.busy} title={tips[s.action] ? tip(tips[s.action]!) : undefined}
      onclick={() => next(p, s.action)}>{p.busy ? 'Um momento…' : s.label}</button>
  {/if}
  <button class="btn add-pane" title="Adicionar novo pane ao grid (Agente, Browser LIVE, Squad)" onclick={addPaneMenu}>
    <Icon name="plus" size={13} />
    <span class="kicker-btn">PANE</span>
  </button>
  <button class="btn ai-toggle" class:active={p.aiDock.open} title="Mostrar/ocultar painel de IAs à direita (Ctrl+Shift+A)"
    onclick={() => (p.aiDock.open = !p.aiDock.open)}>
    <Icon name="agents" size={14} />
    <span>IAs</span>
    {#if p.agentSessions.length}<span class="tnum cnt">{p.agentSessions.length}</span>{/if}
  </button>
</div>

<style>
  .bar {
    display: flex; align-items: center; gap: 8px; height: 40px; flex: none;
    padding: 0 10px; background: var(--surface-1); border-bottom: 1px solid var(--border);
  }
  .part {
    display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 8px;
    border-radius: var(--radius-control); min-width: 0; max-width: 240px; font-size: 12.5px;
    color: var(--text-2); transition: background-color 120ms ease, color 120ms ease;
  }
  .part:hover { background: var(--surface-2); color: var(--text); }
  .sep { color: var(--text-3); }
  .name { font-size: 13px; font-weight: 600; letter-spacing: -0.015em; flex-shrink: 2; }
  .main { padding: 4px 12px; }
  .add-pane { padding: 4px 10px; gap: 4px; border-color: color-mix(in srgb, var(--blood-500) 45%, transparent); color: var(--blood-400); }
  .add-pane:hover { background: var(--blood-900); border-color: var(--blood-500); color: var(--text); }
  .kicker-btn { font-family: var(--font-mono); font-size: 10.5px; font-weight: 600; letter-spacing: 0.08em; }
  .ai-toggle { padding: 4px 10px; gap: 5px; }
  .ai-toggle.active {
    background: var(--blood-900);
    border-color: color-mix(in srgb, var(--blood-500) 60%, transparent);
    color: var(--text);
  }
  .cnt { font-size: 10.5px; color: var(--text-3); }
  .ai-toggle.active .cnt { color: var(--blood-400); }
</style>
