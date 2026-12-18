<script lang="ts">
  import { github } from '../../stores/api'
  import { gh } from '../../stores/github.svelte'
  import type { GhAccount } from '../../stores/types'
  import { confirm, toast } from '../../stores/ui.svelte'
  import Avatar from './Avatar.svelte'
  import Identity from './Identity.svelte'

  let { done }: { done: () => void } = $props()
  let editing = $state<GhAccount | null>(null)

  async function remove(a: GhAccount) {
    const ok = await confirm(`Remover a conta ${a.nick}?`, 'O acesso é apagado deste computador e cancelado no GitHub. Seus projetos e pastas continuam como estão.', 'Remover conta', true)
    if (!ok) return
    const revoked = await gh.run(() => github.removeAccount(a.id))
    if (revoked === undefined) return
    await gh.load()
    toast(revoked ? 'Conta removida.' : 'Conta removida deste computador. O GitHub não respondeu: para cancelar o acesso lá, abra Settings, Applications.', !revoked)
  }
</script>

{#if editing}
  <Identity account={editing} title={editing.login} text="Como você aparece nas versões salvas com esta conta." label="Salvar" done={() => (editing = null)} />
{:else}
  <div class="stack">
    <h3>Contas do GitHub</h3>
    {#each gh.accounts as a (a.id)}
      <div class="a">
        <Avatar {a} size={34} />
        <div class="grow"><b class="ell">{a.nick}</b><div class="muted ell">{a.login}, {a.email}</div></div>
        <button class="btn" onclick={() => (editing = { ...a })}>Editar</button>
        <button class="btn danger" onclick={() => remove(a)}>Remover</button>
      </div>
    {:else}
      <p class="muted">Nenhuma conta conectada.</p>
    {/each}
    <div class="actions">
      <button class="btn" onclick={done}>Fechar</button>
      <button class="btn primary" onclick={() => gh.login()}>{gh.accounts.length ? 'Adicionar outra conta' : 'Entrar com o GitHub'}</button>
    </div>
  </div>
{/if}

<style>
  .a { display: flex; align-items: center; gap: 10px; }
</style>
