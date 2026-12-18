<script lang="ts">
  import type { Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import type { MemoryEntry } from '../stores/types'
  import { attempt, confirm, toast } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'

  let { p }: { p: Project } = $props()

  let items = $state<MemoryEntry[]>([])
  let query = $state('')
  let editor = $state<{ id: string; key: string; tags: string; content: string; global: boolean } | null>(null)

  async function load() {
    const r = await attempt(api.listMemory(p.ws.id, query.trim() || null))
    if (r) items = r
  }

  $effect(() => {
    void [p.ws.id, query]
    void load()
  })

  function startNew() {
    editor = { id: crypto.randomUUID(), key: '', tags: '', content: '', global: false }
  }

  function startEdit(m: MemoryEntry) {
    editor = { id: m.id, key: m.key, tags: m.tags, content: m.content, global: !m.workspaceId }
  }

  async function save(e: SubmitEvent) {
    e.preventDefault()
    if (!editor || !editor.key.trim() || !editor.content.trim()) return
    await attempt(
      api.saveMemory({
        id: editor.id,
        workspaceId: editor.global ? null : p.ws.id,
        key: editor.key.trim(),
        tags: editor.tags.trim(),
        content: editor.content,
        author: 'usuário',
        updatedAt: Date.now(),
      }),
    )
    editor = null
    toast('Memória compartilhada salva.')
    await load()
  }

  async function remove(m: MemoryEntry) {
    if (!(await confirm(`Remover memória "${m.key}"?`, 'Os agentes deixarão de ver este registro.', 'Remover', true))) return
    await attempt(api.deleteMemory(m.id))
    await load()
  }

  async function inject(m: MemoryEntry) {
    const ok = await p.sendPromptToActive(`[Memória compartilhada: ${m.key}]\n${m.content}`)
    if (ok) toast(`Memória "${m.key}" enviada à IA ativa.`)
    else {
      await navigator.clipboard.writeText(m.content)
      toast('Memória copiada para a área de transferência.')
    }
  }
</script>

<div class="panel-head">
  <span class="grow">Memória Compartilhada</span>
  <button class="ib" aria-label="Atualizar" title="Atualizar" onclick={load}><Icon name="refresh" size={14} /></button>
  <button class="ib" aria-label="Nova memória" title="Nova memória" onclick={startNew}><Icon name="plus" size={15} /></button>
</div>

<div class="scroll body">
  <p class="muted intro">
    Persistida entre sessões e acessível por todos os agentes via MCP (<code>memory_get</code>, <code>memory_set</code>, <code>memory_search</code>).
  </p>

  <input class="field" bind:value={query} placeholder="Buscar por chave, tag ou conteúdo..." aria-label="Buscar memória" />

  {#if editor}
    <form class="mgk-card form" onsubmit={save}>
      <div class="kicker">Entrada de Memória</div>
      <input class="field" bind:value={editor.key} placeholder="Chave (ex: decisao-db, arquitetura)" required />
      <input class="field" bind:value={editor.tags} placeholder="Tags (ex: backend, auth, api)" />
      <textarea class="field" rows="4" bind:value={editor.content} placeholder="Fato, decisão técnica, convenção ou contexto persistente..." required></textarea>
      <label class="chk"><input type="checkbox" bind:checked={editor.global} /> Compartilhar entre todos os projetos (Global)</label>
      <div class="row end">
        <button type="button" class="btn" onclick={() => (editor = null)}>Cancelar</button>
        <button type="submit" class="btn primary">Salvar</button>
      </div>
    </form>
  {/if}

  {#each items as m (m.id)}
    <article class="mgk-card mgk-ticks card">
      <span class="mgk-tick-tr" aria-hidden="true"></span>
      <span class="mgk-tick-bl" aria-hidden="true"></span>
      <div class="row">
        <strong class="ell grow key">{m.key}</strong>
        <span class="pill">{m.workspaceId ? 'Projeto' : 'Global'}</span>
      </div>
      <p class="content">{m.content}</p>
      <div class="row foot">
        <span class="kicker ell grow">por {m.author}{m.tags ? ` · ${m.tags}` : ''}</span>
        <button class="ib" title="Enviar à IA ativa" onclick={() => inject(m)}><Icon name="up" size={13} /></button>
        <button class="ib" title="Editar" onclick={() => startEdit(m)}><Icon name="edit" size={13} /></button>
        <button class="ib" title="Remover" onclick={() => remove(m)}><Icon name="trash" size={13} /></button>
      </div>
    </article>
  {:else}
    <div class="empty-box">
      <p class="muted">Nenhuma memória registrada ainda.</p>
      <button class="btn primary" onclick={startNew}>Adicionar memória</button>
    </div>
  {/each}
</div>

<style>
  .body { padding: 10px; display: flex; flex-direction: column; gap: 8px; }
  .intro { font-size: 12px; }
  code { font-family: var(--font-mono); font-size: 11px; color: var(--blood-400); }
  .form { padding: 10px; display: grid; gap: 8px; border-color: var(--blood-500); }
  .form textarea { resize: vertical; }
  .chk { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--text-2); }
  .chk input { accent-color: var(--blood-500); }
  .end { justify-content: flex-end; }
  .card { padding: 10px; display: grid; gap: 6px; }
  .key { font-family: var(--font-mono); font-size: 12.5px; color: var(--text); }
  .content { font-size: 12px; color: var(--text-2); white-space: pre-wrap; max-height: 110px; overflow: auto; }
  .empty-box { padding: 18px 8px; display: grid; justify-items: center; gap: 10px; text-align: center; }
</style>
