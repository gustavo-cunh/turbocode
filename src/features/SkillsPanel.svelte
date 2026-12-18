<script lang="ts">
  import type { Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import type { SkillItem } from '../stores/types'
  import { attempt, confirm, toast } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'

  let { p }: { p: Project } = $props()

  const CATALOG: Omit<SkillItem, 'enabled' | 'installedAt'>[] = [
    {
      id: 'mangekyou-ui',
      name: 'MANGEKYOU UI System',
      category: 'Design',
      description: 'Estética noturna operacional com acento carmesim (regra dos 10%), Geist + JetBrains Mono e cards técnicos.',
      instructions: 'Siga o Design System MANGEKYOU: fundo #060608, superfícies #0c0c10/#111116/#17171d, acento único #e11d2e em no máximo 10% da tela, sem azul genérico, números tabulares .tnum e rótulos .kicker.',
      builtin: true,
    },
    {
      id: 'maestro-swarm',
      name: 'Maestro Multi-Agente',
      category: 'Orquestração',
      description: 'Decompõe tarefas complexas, dispara subagentes especializados em paralelo via spawn_agent e consolida resultados.',
      instructions: 'Atue como Maestro: antes de codar, quebre a tarefa em frentes independentes, use list_available_agents e spawn_agent para delegar trabalho em paralelo, salve decisões na memória compartilhada (memory_set) e revise o resultado final.',
      builtin: true,
    },
    {
      id: 'rust-tauri-pro',
      name: 'Rust & Tauri 2 Expert',
      category: 'Backend',
      description: 'Boas práticas de Tauri v2, comandos assíncronos, segurança de capabilities/CSP e baixo uso de memória.',
      instructions: 'Ao desenvolver em Rust/Tauri 2: mantenha a lógica fora da camada de comandos, use spawn_blocking para I/O pesado, valide caminhos relativos e rode cargo check antes de finalizar.',
      builtin: true,
    },
    {
      id: 'security-auditor',
      name: 'Security & Diff Auditor',
      category: 'Segurança',
      description: 'Audita diffs, autenticação, injeção de comandos, segredos vazados e permissões.',
      instructions: 'Revise cada alteração buscando vulnerabilidades OWASP, segredos hardcoded, path traversal, XSS e permissões excessivas. Relate severidade e correção objetiva.',
      builtin: true,
    },
    {
      id: 'tdd-qa-guardian',
      name: 'TDD & QA Automator',
      category: 'Testes',
      description: 'Escreve testes unitários e E2E antes da implementação e valida regressões automaticamente.',
      instructions: 'Siga o ciclo RED-GREEN-REFACTOR: escreva o teste que reproduz o bug ou requisito primeiro, implemente o mínimo para passar e execute a suíte completa antes de responder.',
      builtin: true,
    },
    {
      id: 'frontend-perf',
      name: 'React / Svelte Performance',
      category: 'Frontend',
      description: 'Elimina re-renders desnecessários, otimiza bundles e garante acessibilidade WCAG.',
      instructions: 'Otimize reatividade, evite polling desnecessário, mantenha foco visível, contraste AA e bundles enxutos.',
      builtin: true,
    },
    {
      id: 'sql-architect',
      name: 'SQL & Schema Architect',
      category: 'Dados',
      description: 'Modelagem relacional, índices compostos, migrações seguras e otimização de queries.',
      instructions: 'Projete migrações idempotentes, crie índices para colunas filtradas frequentemente e evite queries N+1.',
      builtin: true,
    },
  ]

  let tab = $state<'market' | 'installed'>('market')
  let installed = $state<SkillItem[]>([])
  let query = $state('')
  let creating = $state<{ name: string; category: string; description: string; instructions: string } | null>(null)

  async function load() {
    const r = await attempt(api.listSkills())
    if (r) installed = r
  }

  $effect(() => {
    void load()
  })

  const isInstalled = (id: string) => installed.some((s) => s.id === id)
  const match = (s: { name: string; category: string; description: string }) =>
    !query.trim() || `${s.name} ${s.category} ${s.description}`.toLowerCase().includes(query.trim().toLowerCase())

  async function installBuiltin(c: Omit<SkillItem, 'enabled' | 'installedAt'>) {
    await attempt(api.saveSkill({ ...c, enabled: true, installedAt: Date.now() }))
    toast(`Skill "${c.name}" instalada e disponível via MCP.`)
    await load()
  }

  async function toggleEnabled(s: SkillItem) {
    await attempt(api.saveSkill({ ...s, enabled: !s.enabled }))
    await load()
  }

  async function remove(s: SkillItem) {
    if (!(await confirm(`Desinstalar "${s.name}"?`, 'Os agentes deixarão de enxergar esta skill via MCP.', 'Desinstalar', true))) return
    await attempt(api.deleteSkill(s.id))
    await load()
  }

  async function saveCustom(e: SubmitEvent) {
    e.preventDefault()
    if (!creating || !creating.name.trim() || !creating.instructions.trim()) return
    const id = creating.name.trim().toLowerCase().replace(/[^a-z0-9]+/g, '-') + '-' + Math.random().toString(36).slice(2, 5)
    await attempt(
      api.saveSkill({
        id,
        name: creating.name.trim(),
        category: creating.category.trim() || 'Custom',
        description: creating.description.trim(),
        instructions: creating.instructions,
        enabled: true,
        builtin: false,
        installedAt: Date.now(),
      }),
    )
    creating = null
    toast('Skill personalizada criada e ativada.')
    tab = 'installed'
    await load()
  }

  async function applyToAgent(s: { name: string; instructions: string }) {
    const ok = await p.sendPromptToActive(`[Aplicar Skill: ${s.name}]\n${s.instructions}`)
    if (ok) toast(`Skill "${s.name}" enviada à IA ativa.`)
    else {
      await navigator.clipboard.writeText(s.instructions)
      toast('Instruções da skill copiadas.')
    }
  }
</script>

<div class="panel-head">
  <span class="grow">Marketplace de Skills</span>
  <button class="ib" aria-label="Criar skill personalizada" title="Criar skill personalizada"
    onclick={() => (creating = { name: '', category: '', description: '', instructions: '' })}>
    <Icon name="plus" size={15} />
  </button>
</div>

<div class="subtabs" role="tablist">
  <button role="tab" aria-selected={tab === 'market'} class:on={tab === 'market'} onclick={() => (tab = 'market')}>Marketplace</button>
  <button role="tab" aria-selected={tab === 'installed'} class:on={tab === 'installed'} onclick={() => (tab = 'installed')}>
    Instaladas ({installed.length})
  </button>
</div>

<div class="scroll body">
  <input class="field" bind:value={query} placeholder="Buscar skills por nome ou categoria..." aria-label="Buscar skills" />

  {#if creating}
    <form class="mgk-card form" onsubmit={saveCustom}>
      <div class="kicker">Nova Skill Personalizada</div>
      <input class="field" bind:value={creating.name} placeholder="Nome da skill" required />
      <input class="field" bind:value={creating.category} placeholder="Categoria (ex: Frontend, DevOps)" />
      <input class="field" bind:value={creating.description} placeholder="Descrição curta" />
      <textarea class="field" rows="4" bind:value={creating.instructions} placeholder="Instruções que os agentes devem seguir..." required></textarea>
      <div class="row end">
        <button type="button" class="btn" onclick={() => (creating = null)}>Cancelar</button>
        <button type="submit" class="btn primary">Criar e Instalar</button>
      </div>
    </form>
  {/if}

  {#if tab === 'market'}
    {#each CATALOG.filter(match) as c (c.id)}
      {@const has = isInstalled(c.id)}
      <article class="mgk-card mgk-ticks card">
        <span class="mgk-tick-tr" aria-hidden="true"></span>
        <span class="mgk-tick-bl" aria-hidden="true"></span>
        <div class="row">
          <strong class="ell grow">{c.name}</strong>
          <span class="pill">{c.category}</span>
        </div>
        <p class="muted desc">{c.description}</p>
        <div class="row end">
          {#if has}
            <span class="pill ok">Instalada</span>
            <button class="btn tiny" onclick={() => applyToAgent(c)}>Usar agora</button>
          {:else}
            <button class="btn primary tiny" onclick={() => installBuiltin(c)}>Instalar</button>
          {/if}
        </div>
      </article>
    {/each}
  {:else}
    {#each installed.filter(match) as s (s.id)}
      <article class="mgk-card card">
        <div class="row">
          <strong class="ell grow">{s.name}</strong>
          <span class="pill {s.enabled ? 'ok' : ''}">{s.enabled ? 'Ativa' : 'Pausada'}</span>
        </div>
        {#if s.description}<p class="muted desc">{s.description}</p>{/if}
        <div class="row">
          <button class="btn tiny" onclick={() => toggleEnabled(s)}>{s.enabled ? 'Pausar' : 'Ativar'}</button>
          <button class="btn tiny" onclick={() => applyToAgent(s)}>Enviar à IA</button>
          <span class="grow"></span>
          <button class="ib" title="Desinstalar" onclick={() => remove(s)}><Icon name="trash" size={13} /></button>
        </div>
      </article>
    {:else}
      <p class="empty">Nenhuma skill instalada. Explore o Marketplace para instalar em 1 clique.</p>
    {/each}
  {/if}
</div>

<style>
  .subtabs { display: flex; gap: 4px; padding: 8px 10px; border-bottom: 1px solid var(--border); }
  .subtabs button {
    flex: 1; padding: 5px 8px; border-radius: var(--radius-control); border: 1px solid var(--border);
    background: var(--surface-2); font-family: var(--font-mono); font-size: 10.5px; text-transform: uppercase;
    letter-spacing: 0.06em; color: var(--text-3);
  }
  .subtabs button.on { background: var(--blood-900); border-color: color-mix(in srgb, var(--blood-500) 60%, transparent); color: var(--text); }
  .body { padding: 10px; display: flex; flex-direction: column; gap: 8px; }
  .form { padding: 10px; display: grid; gap: 8px; border-color: var(--blood-500); }
  .form textarea { resize: vertical; }
  .card { padding: 10px; display: grid; gap: 6px; }
  .desc { font-size: 12px; }
  .tiny { padding: 3px 9px; font-size: 11px; }
  .end { justify-content: flex-end; }
</style>
