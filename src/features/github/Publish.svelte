<script lang="ts">
  import type { Project } from '../../stores/app.svelte'
  import { gh } from '../../stores/github.svelte'
  import { tip, w } from '../../stores/text.svelte'

  let { p, done }: { p: Project; done: (ok: boolean) => void } = $props()
  // svelte-ignore state_referenced_locally
  let account = $state(p.git?.account ?? gh.account?.id ?? 0)
  // O GitHub não aceita acentos nem espaços no nome.
  // svelte-ignore state_referenced_locally
  let name = $state(p.ws.name.normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[^\w.-]+/g, '-').replace(/^-+|-+$/g, ''))
  let description = $state('')
  let isPrivate = $state(true)
  let org = $state('')
  let busy = $state(false)
  const login = $derived(gh.accounts.find((a) => a.id === account)?.login)
  const owners = $derived((gh.owners[account] ?? []).filter((o) => o !== login))

  async function publish(e: Event) {
    e.preventDefault()
    busy = true
    const ok = await gh.run(() => p.fs.gh.publish(account, { org, name: name.trim(), description: description.trim(), private: isPrivate }).then(() => true), p)
    busy = false
    await p.refreshGit()
    // Se o projeto chegou a ser criado e só o envio falhou, a barra passa a oferecer "Enviar".
    if (ok || p.git?.hasRemote) done(ok === true)
  }
  async function login1() {
    const a = await gh.login()
    if (a) account = a.id
  }
</script>

{#if !gh.accounts.length}
  <div class="stack">
    <div><h3>{w('publish')}</h3><p class="muted">Conecte sua conta do GitHub para guardar o projeto lá. Se ainda não tem uma, crie de graça em github.com.</p></div>
    <div class="actions"><button class="btn" onclick={() => done(false)}>Cancelar</button><button class="btn primary" onclick={login1}>Entrar com o GitHub</button></div>
  </div>
{:else}
  <form onsubmit={publish}>
    <div><h3>{w('publish')}</h3><p class="muted">O projeto inteiro é enviado. Arquivos com senhas, como .env, ficam só no computador quando a pasta ainda não tem regras próprias (.gitignore).</p></div>
    {#if gh.accounts.length > 1}
      <label class="f">Conta<select class="field" bind:value={account} onchange={() => (org = '')}>{#each gh.accounts as a}<option value={a.id}>{a.nick} ({a.login})</option>{/each}</select></label>
    {/if}
    {#if owners.length}
      <label class="f">Onde criar<select class="field" bind:value={org}><option value="">Na minha conta ({login})</option>{#each owners as o}<option value={o}>Em {o}</option>{/each}</select></label>
    {/if}
    <label class="f">Nome do projeto<input class="field" bind:value={name} required pattern="[A-Za-z0-9._\-]+" title="Letras sem acento, números, pontos e traços" /></label>
    <label class="f">Descrição (opcional)<input class="field" bind:value={description} /></label>
    <label class="c"><input type="radio" bind:group={isPrivate} value={true} /><span><b>Privado</b><br /><span class="muted">Só você e quem você convidar veem.</span></span></label>
    <label class="c"><input type="radio" bind:group={isPrivate} value={false} /><span><b>Público</b><br /><span class="muted">Qualquer pessoa na internet vê.</span></span></label>
    <div class="actions">
      <button type="button" class="btn" onclick={() => done(false)}>Cancelar</button>
      <button class="btn primary" title={tip('publish')} disabled={busy}>{busy ? 'Publicando…' : 'Publicar'}</button>
    </div>
  </form>
{/if}
