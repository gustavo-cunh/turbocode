<script lang="ts">
  import { openUrl } from '@tauri-apps/plugin-opener'
  import type { Project } from '../../stores/app.svelte'
  import { gh } from '../../stores/github.svelte'
  import type { PullsView } from '../../stores/types'
  import { ago, explain, pullStates, tip, w } from '../../stores/text.svelte'
  import Hint from './Hint.svelte'
  import { newLine, next } from './actions'

  let { p }: { p: Project } = $props()
  let view = $state<PullsView | null>(null)
  let problem = $state<ReturnType<typeof explain>>(null)
  let title = $state('')
  let body = $state('')
  let base = $state('')

  const ready = $derived(!!p.git?.slug && !!p.git.account)
  const onMain = $derived(!!view && p.git?.line === view.base && p.git?.slug === view.target)
  const mine = $derived(view?.pulls.find((x) => x.head === p.git?.line && (x.state === 'open' || x.state === 'draft')))

  async function load() {
    try {
      view = await p.fs.gh.pulls()
      base ||= view.base
      problem = null
    } catch (err) {
      problem = explain(err) ?? { title: 'Não deu certo', text: String(err), code: '', detail: '' }
    }
  }
  $effect(() => {
    if (ready) void load()
  })

  async function create() {
    const r = await p.act('review', () => p.fs.gh.createPull(title, body, base), 'Pedido de revisão criado.')
    if (!r) return
    title = body = ''
    await load()
  }
</script>

<div class="scroll">
  {#if p.git && !p.git.slug}
    <div class="empty">
      <p>Pedidos de revisão funcionam com projetos que estão no GitHub.</p>
      {#if !p.git.hasRemote}<button class="btn primary" onclick={() => next(p, 'publish')}>{w('publish')}</button>{/if}
    </div>
  {:else if p.git && !ready}
    <div class="empty"><p>Escolha a conta do GitHub que você usa neste projeto.</p><button class="btn primary" onclick={() => gh.chooseAccount(p)}>Escolher a conta</button></div>
  {:else if problem}
    <div class="empty"><p><strong>{problem.title}.</strong> {problem.text}</p><button class="btn" onclick={() => gh.run(() => p.fs.gh.pulls(), p).then(load)}>{problem.label ?? 'Tentar de novo'}</button></div>
  {:else if view}
    <div class="box">
      <Hint id="review">Um pedido de revisão (Pull Request) mostra suas mudanças a outras pessoas antes de elas entrarem na linha principal.</Hint>
      {#if onMain}
        <p class="muted">Você está em {view.base}, a linha principal. Crie uma linha de trabalho com suas mudanças para pedir revisão.</p>
        <button class="btn" onclick={() => newLine(p)}>{w('newLine')}</button>
      {:else if mine}
        <p class="muted">Esta linha já tem um pedido aberto. As próximas versões que você enviar entram nele.</p>
      {:else}
        <form onsubmit={(e) => { e.preventDefault(); void create() }}>
          <input class="field" bind:value={title} placeholder="O que você quer que revisem?" aria-label="Título do pedido" />
          <textarea class="field" rows="3" bind:value={body} placeholder="Explique o que mudou e por quê (opcional)" aria-label="Descrição do pedido"></textarea>
          <label class="muted">De <strong>{p.git?.line}</strong> para <input class="field base" bind:value={base} aria-label="Linha que recebe" /></label>
          {#if p.git?.slug !== view.target}<p class="muted">O pedido vai para o projeto original, {view.target}.</p>{/if}
          <button class="btn primary" title={tip('newReview')} disabled={!title.trim() || !base.trim() || !!p.busy}>{p.busy === 'review' ? 'Enviando…' : w('newReview')}</button>
        </form>
      {/if}
    </div>
    {#each view.pulls as x (x.number)}
      <button class="pr" title="Abrir no GitHub" onclick={() => openUrl(x.url)}>
        <span class="t">{x.title}</span>
        <span class="muted"><span class={x.state}>{pullStates[x.state] ?? x.state}</span>, nº {x.number}, por {x.author}, {ago(Date.parse(x.createdAt))}</span>
      </button>
    {:else}<p class="empty">Nenhum pedido de revisão ainda.</p>{/each}
  {:else}
    <p class="empty">Carregando…</p>
  {/if}
</div>

<style>
  .box, form { display: grid; gap: 8px; }
  .box { padding: 10px 12px 12px; }
  .empty { display: grid; gap: 10px; justify-items: start; }
  label { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .base { width: auto; flex: 1; min-width: 60px; }
  .pr { display: grid; width: 100%; padding: 9px 12px; text-align: left; border-top: 1px solid var(--border); transition: background-color 120ms ease; }
  .pr:hover { background: var(--surface-2); }
  .pr .muted { font-size: 11.5px; color: var(--text-3); }
  .t { overflow-wrap: anywhere; font-weight: 500; }
  .open { color: var(--warn); }
  .merged { color: var(--ok); }
</style>
