<script lang="ts">
  import { onMount } from 'svelte'
  import { openUrl } from '@tauri-apps/plugin-opener'
  import { github } from '../../stores/api'
  import { gh } from '../../stores/github.svelte'
  import { explain, plain } from '../../stores/text.svelte'
  import type { GhAccount, LoginCode } from '../../stores/types'
  import Icon from '../../ui/Icon.svelte'
  import Identity from './Identity.svelte'

  let { setup, done }: { setup: boolean; done: (a: GhAccount | null) => void } = $props()
  // svelte-ignore state_referenced_locally
  let step = $state<'setup' | 'code' | 'error' | 'ready'>(setup || !gh.state?.configured ? 'setup' : 'code')
  let code = $state<LoginCode | null>(null)
  let copied = $state(false)
  let account = $state<GhAccount | null>(null)
  let problem = $state<{ title: string; text: string; label?: string; setup?: boolean } | null>(null)
  let clientId = $state('')
  let gone = false

  onMount(() => {
    if (step === 'code') void begin()
    return () => {
      gone = true
      void github.cancelLogin()
    }
  })

  async function begin() {
    step = 'code'
    code = null
    problem = null
    try {
      code = await github.startLogin()
      const a = await github.finishLogin()
      if (gone) return
      account = a
      gh.select(a.id)
      await gh.load()
      step = 'ready'
    } catch (err) {
      const e = explain(err)
      if (gone || e?.code === 'CANCELLED') return
      problem = e ? { ...e, setup: e.fix === 'setup' } : { title: 'Não foi possível entrar', text: plain(err) }
      step = 'error'
    }
  }
  async function copyAndOpen() {
    await navigator.clipboard.writeText(code!.code)
    copied = true
    await openUrl(code!.url)
  }
  async function saveId(e: Event) {
    e.preventDefault()
    if ((await gh.run(() => github.setClientId(clientId).then(() => true))) !== true) return
    await gh.load()
    void begin()
  }
</script>

{#if step === 'setup'}
  <form onsubmit={saveId}>
    <div>
      <h3>Antes do primeiro login</h3>
      <p class="muted">O GitHub pede que o EditorProMax seja registrado. É gratuito, feito uma vez só e leva uns dois minutos.</p>
    </div>
    <ol>
      <li>Abra a página de registro no GitHub: <button type="button" class="link" onclick={() => openUrl('https://github.com/settings/applications/new')}>abrir a página</button></li>
      <li>Em "Application name" escreva <b>EditorProMax</b>. Em "Homepage URL" e "Authorization callback URL" escreva <b>http://localhost</b>.</li>
      <li>Marque <b>Enable Device Flow</b> e clique em "Register application".</li>
      <li>Copie o <b>Client ID</b> que aparece e cole aqui. Ele é público; não copie nenhum "client secret".</li>
    </ol>
    <label class="f">Client ID<input class="field" bind:value={clientId} placeholder="Ov23li…" autocomplete="off" spellcheck="false" /></label>
    <div class="actions">
      <button type="button" class="btn" onclick={() => done(null)}>Cancelar</button>
      <button class="btn primary" disabled={!clientId.trim()}>Continuar</button>
    </div>
  </form>
{:else if step === 'code'}
  <div class="stack">
    <div>
      <h3>Entrar com o GitHub</h3>
      <p class="muted">Você confirma o login na página do próprio GitHub. O EditorProMax nunca vê sua senha.</p>
    </div>
    {#if code}
      <p>1. Copie este código:</p>
      <output class="code" aria-label="Código de login">{code.code}</output>
      <p>2. Cole na página do GitHub que vai abrir no navegador e autorize.</p>
      <button class="btn primary big" onclick={copyAndOpen}><Icon name="copy" size={15} /> Copiar código e abrir o GitHub</button>
      <p class="muted" role="status">{copied ? 'Esperando você autorizar no navegador. Esta janela continua sozinha.' : `O código vale por ${code.minutes} minutos.`}</p>
    {:else}
      <p class="muted" role="status">Pedindo um código ao GitHub…</p>
    {/if}
    <div class="actions"><button class="btn" onclick={() => done(null)}>Cancelar</button></div>
  </div>
{:else if step === 'error' && problem}
  <div class="stack">
    <div><h3>{problem.title}</h3><p class="muted">{problem.text}</p></div>
    <div class="actions">
      <button class="btn" onclick={() => done(null)}>Cancelar</button>
      <button class="btn primary" onclick={() => (problem?.setup ? (step = 'setup') : begin())}>{problem.label ?? 'Tentar de novo'}</button>
    </div>
  </div>
{:else if account}
  <Identity {account} title="Tudo certo, {account.name.split(' ')[0]}!" text="Confira como você aparece nas versões que salvar. Dá para mudar depois."
    label="Concluir" done={(a) => done(a ?? account)} />
{/if}

<style>
  ol { margin: 0; padding-left: 20px; display: grid; gap: 8px; line-height: 1.5; color: var(--text-2); }
  .link { color: var(--blood-400); text-decoration: underline; text-underline-offset: 2px; }
  .code {
    display: block; padding: 14px; text-align: center;
    font: 600 28px/1 var(--font-mono); font-variant-numeric: tabular-nums; letter-spacing: 0.14em;
    background: var(--code-bg); border: 1px solid var(--border-strong); border-radius: var(--radius-card);
    color: var(--text); user-select: all;
  }
  .big { display: flex; align-items: center; justify-content: center; gap: 8px; padding: 9px; }
</style>
