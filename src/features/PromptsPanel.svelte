<script lang="ts">
  import type { Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import type { PromptItem } from '../stores/types'
  import { attempt, confirm, toast } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'

  let { p }: { p: Project } = $props()

  const INSTRUCTION_FILES = [
    { path: 'AGENTS.md', desc: 'Instruções universais compartilhadas entre agentes' },
    { path: 'CLAUDE.md', desc: 'Contexto e regras para Claude Code' },
    { path: 'GEMINI.md', desc: 'Contexto e regras para Gemini CLI' },
    { path: '.github/copilot-instructions.md', desc: 'Instruções para GitHub Copilot' },
  ]

  let tab = $state<'prompts' | 'instructions'>('prompts')
  let prompts = $state<PromptItem[]>([])
  let query = $state('')
  let scope = $state<'all' | 'global' | 'project'>('all')
  let existing = $state<Record<string, boolean>>({})
  let editor = $state<{ id: string; title: string; category: string; body: string; projectOnly: boolean } | null>(null)

  const filtered = $derived(
    prompts.filter((x) => {
      if (scope === 'global' && x.workspaceId) return false
      if (scope === 'project' && x.workspaceId !== p.ws.id) return false
      if (!query.trim()) return true
      const q = query.trim().toLowerCase()
      return `${x.title} ${x.category} ${x.body}`.toLowerCase().includes(q)
    }),
  )

  async function loadPrompts() {
    const r = await attempt(api.listPrompts(p.ws.id))
    if (r) prompts = r
  }

  async function checkInstructions() {
    const times = await p.fs.stat(INSTRUCTION_FILES.map((f) => f.path)).catch(() => [])
    const map: Record<string, boolean> = {}
    INSTRUCTION_FILES.forEach((f, i) => {
      map[f.path] = (times[i] ?? 0) > 0
    })
    existing = map
  }

  $effect(() => {
    void p.ws.id
    void loadPrompts()
    void checkInstructions()
  })

  function startNew() {
    editor = { id: crypto.randomUUID(), title: '', category: '', body: '', projectOnly: false }
  }

  function startEdit(item: PromptItem) {
    editor = {
      id: item.id,
      title: item.title,
      category: item.category,
      body: item.body,
      projectOnly: item.workspaceId === p.ws.id,
    }
  }

  async function save(e: SubmitEvent) {
    e.preventDefault()
    if (!editor || !editor.title.trim() || !editor.body.trim()) return
    await attempt(
      api.savePrompt({
        id: editor.id,
        workspaceId: editor.projectOnly ? p.ws.id : null,
        title: editor.title.trim(),
        category: editor.category.trim(),
        body: editor.body,
        updatedAt: Date.now(),
      }),
    )
    editor = null
    toast('Prompt salvo.')
    await loadPrompts()
  }

  async function remove(item: PromptItem) {
    if (!(await confirm(`Excluir "${item.title}"?`, 'O prompt será removido permanentemente.', 'Excluir', true))) return
    await attempt(api.deletePrompt(item.id))
    await loadPrompts()
  }

  async function sendToAgent(item: PromptItem) {
    const ok = await p.sendPromptToActive(item.body)
    if (ok) {
      toast(`Prompt "${item.title}" enviado ao agente ativo.`)
    } else {
      await navigator.clipboard.writeText(item.body)
      toast('Nenhum agente em execução — prompt copiado para a área de transferência.')
    }
  }

  async function copy(text: string) {
    await navigator.clipboard.writeText(text)
    toast('Copiado para a área de transferência.')
  }

  async function openOrCreateInstruction(path: string) {
    if (!existing[path]) {
      const template = `# Instruções do Projeto (${p.ws.name})\n\n## Arquitetura & Stack\n- Descreva a stack e convenções principais.\n\n## Regras para Agentes\n- Rode os testes e o build antes de finalizar.\n- Mantenha alterações focadas e consistentes com o estilo do projeto.\n`
      await attempt(p.fs.write(path, template, null))
      await checkInstructions()
      void p.refreshTree()
    }
    await p.openFile(path)
  }

  async function syncFromAgentsMd() {
    if (!existing['AGENTS.md']) {
      return toast('Crie o arquivo AGENTS.md primeiro para sincronizar.', true)
    }
    const lost = ['CLAUDE.md', 'GEMINI.md'].filter((f) => existing[f])
    const sure = !lost.length || (await confirm(
      `Substituir ${lost.join(' e ')}?`,
      `O que está escrito em ${lost.join(' e ')} será trocado pelo conteúdo de AGENTS.md.`,
      'Substituir',
      true,
    ))
    if (!sure) return
    const content = await attempt(p.fs.read('AGENTS.md'))
    if (!content) return
    await attempt(p.fs.write('CLAUDE.md', content.text, null))
    await attempt(p.fs.write('GEMINI.md', content.text, null))
    await checkInstructions()
    void p.refreshTree()
    toast('AGENTS.md sincronizado com CLAUDE.md e GEMINI.md.')
  }
</script>

<div class="panel-head">
  <span class="grow">Textos prontos e instruções</span>
  {#if tab === 'prompts'}
    <button class="ib" aria-label="Novo prompt" title="Novo prompt" onclick={startNew}><Icon name="plus" size={15} /></button>
  {:else}
    <button class="ib" aria-label="Atualizar arquivos" title="Atualizar" onclick={checkInstructions}><Icon name="refresh" size={14} /></button>
  {/if}
</div>

<div class="subtabs" role="tablist">
  <button role="tab" aria-selected={tab === 'prompts'} class:on={tab === 'prompts'} onclick={() => (tab = 'prompts')}>Textos prontos</button>
  <button role="tab" aria-selected={tab === 'instructions'} class:on={tab === 'instructions'} onclick={() => (tab = 'instructions')}>Instruções</button>
</div>

<div class="scroll body">
  {#if tab === 'prompts'}
    {#if editor}
      <form class="mgk-card form" onsubmit={save}>
        <div class="kicker">{prompts.some((x) => x.id === editor?.id) ? 'Editar prompt' : 'Novo prompt'}</div>
        <input class="field" bind:value={editor.title} placeholder="Título (ex: Revisar PR de segurança)" required />
        <input class="field" bind:value={editor.category} placeholder="Categoria (opcional, ex: Review, Debug)" />
        <textarea class="field" rows="5" bind:value={editor.body} placeholder="Texto do prompt..." required></textarea>
        <label class="chk"><input type="checkbox" bind:checked={editor.projectOnly} /> Salvar apenas neste projeto</label>
        <div class="row end">
          <button type="button" class="btn" onclick={() => (editor = null)}>Cancelar</button>
          <button type="submit" class="btn primary">Salvar</button>
        </div>
      </form>
    {/if}

    <div class="filters">
      <input class="field" bind:value={query} placeholder="Buscar prompts..." aria-label="Buscar prompts" />
      <div class="row">
        {#each [['all', 'Todos'], ['global', 'Globais'], ['project', 'Projeto']] as [id, label]}
          <button class="chip" class:on={scope === id} onclick={() => (scope = id as typeof scope)}>{label}</button>
        {/each}
      </div>
    </div>

    {#each filtered as item (item.id)}
      <article class="mgk-card mgk-ticks card">
        <span class="mgk-tick-tr" aria-hidden="true"></span>
        <span class="mgk-tick-bl" aria-hidden="true"></span>
        <div class="row">
          <strong class="ell grow">{item.title}</strong>
          {#if item.category}<span class="pill">{item.category}</span>{/if}
        </div>
        <p class="preview">{item.body}</p>
        <div class="row acts">
          <span class="kicker grow">{item.workspaceId ? 'Projeto' : 'Global'}</span>
          <button class="ib" title="Copiar" aria-label="Copiar {item.title}" onclick={() => copy(item.body)}><Icon name="copy" size={13} /></button>
          <button class="ib" title="Editar" aria-label="Editar {item.title}" onclick={() => startEdit(item)}><Icon name="edit" size={13} /></button>
          <button class="ib" title="Excluir" aria-label="Excluir {item.title}" onclick={() => remove(item)}><Icon name="trash" size={13} /></button>
          <button class="btn primary send" onclick={() => sendToAgent(item)}>Enviar</button>
        </div>
      </article>
    {:else}
      <div class="empty-box">
        <p class="muted">{query ? 'Nenhum prompt encontrado.' : 'Nenhum prompt salvo ainda.'}</p>
        <button class="btn primary" onclick={startNew}>Criar primeiro prompt</button>
      </div>
    {/each}
  {:else}
    <p class="muted intro">
      Arquivos de instrução compartilhados entre os agentes em <strong>{p.ws.name}</strong>. Clique para editar no editor integrado.
    </p>
    {#each INSTRUCTION_FILES as f}
      <div class="mgk-card mgk-ticks inst">
        <span class="mgk-tick-tr" aria-hidden="true"></span>
        <span class="mgk-tick-bl" aria-hidden="true"></span>
        <div class="row">
          <code class="grow ell">{f.path}</code>
          {#if existing[f.path]}
            <span class="pill ok">Ativo</span>
          {:else}
            <span class="pill">Ausente</span>
          {/if}
        </div>
        <p class="muted desc">{f.desc}</p>
        <div class="row end">
          <button class="btn" class:primary={!existing[f.path]} onclick={() => openOrCreateInstruction(f.path)}>
            {existing[f.path] ? 'Editar no app' : 'Criar arquivo'}
          </button>
        </div>
      </div>
    {/each}

    <div class="mgk-card sync-box">
      <div class="kicker">Copiar para todos</div>
      <p class="muted desc">Replicar o conteúdo de <code>AGENTS.md</code> para <code>CLAUDE.md</code> e <code>GEMINI.md</code>.</p>
      <button class="btn" disabled={!existing['AGENTS.md']} onclick={syncFromAgentsMd}>Sincronizar AGENTS.md → Todos</button>
    </div>
  {/if}
</div>

<style>
  .subtabs { display: flex; gap: 4px; padding: 8px 10px; border-bottom: 1px solid var(--border); }
  .subtabs button {
    flex: 1; padding: 5px 8px; border-radius: var(--radius-control); border: 1px solid var(--border);
    background: var(--surface-2); font-family: var(--font-mono); font-size: 10.5px; text-transform: uppercase;
    letter-spacing: 0.08em; color: var(--text-3);
  }
  .subtabs button.on { background: var(--blood-900); border-color: color-mix(in srgb, var(--blood-500) 60%, transparent); color: var(--text); }
  .body { padding: 10px; display: flex; flex-direction: column; gap: 8px; }
  .filters { display: grid; gap: 6px; }
  .chip {
    padding: 3px 8px; border-radius: 999px; border: 1px solid var(--border); background: var(--surface-2);
    font-size: 11px; color: var(--text-3);
  }
  .chip.on { border-color: color-mix(in srgb, var(--blood-500) 60%, transparent); background: var(--blood-900); color: var(--text); }
  .form { padding: 10px; display: grid; gap: 8px; border-color: var(--blood-500); }
  .form textarea { resize: vertical; font-family: var(--font-mono); font-size: 12px; }
  .chk { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--text-2); }
  .chk input { accent-color: var(--blood-500); }
  .card, .inst, .sync-box { padding: 10px; display: grid; gap: 6px; }
  .preview {
    font-size: 12px; color: var(--text-2); display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical;
    overflow: hidden; white-space: pre-wrap;
  }
  .acts { margin-top: 2px; }
  .send { padding: 3px 10px; font-size: 11px; }
  .end { justify-content: flex-end; }
  .empty-box { padding: 18px 8px; display: grid; justify-items: center; gap: 10px; text-align: center; }
  .intro { font-size: 12px; }
  .desc { font-size: 12px; }
  code { font-family: var(--font-mono); font-size: 12px; color: var(--text); }
</style>
