<script lang="ts">
  import type { Project } from '../../stores/app.svelte'
  import { gh } from '../../stores/github.svelte'
  import Avatar from './Avatar.svelte'

  let { p, done }: { p: Project; done: (ok: boolean) => void } = $props()

  async function use(id: number | null) {
    const ok = await gh.run(() => p.fs.gh.setAccount(id).then(() => true))
    await p.refreshGit()
    done(ok === true)
  }
  async function add() {
    const a = await gh.login()
    if (a) await use(a.id)
  }
</script>

<div class="stack">
  <div>
    <h3>Com qual conta você quer usar este projeto?</h3>
    <p class="muted">Ela será usada para enviar e receber, inclusive pelos agentes, e assina as versões salvas em {p.ws.name}.</p>
  </div>
  {#each gh.accounts as a (a.id)}
    <button class="opt" class:on={p.git?.account === a.id} onclick={() => use(a.id)}>
      <Avatar {a} size={32} /><span class="grow"><b>{a.nick}</b><br /><span class="muted">{a.login}, {a.email}</span></span>
    </button>
  {/each}
  <button class="opt" class:on={p.git?.accountAsked && p.git.account === null} onclick={() => use(null)}>
    <span class="grow"><b>Nenhuma, usar o que já está neste computador</b><br /><span class="muted">Para quem já configurou o Git por conta própria.</span></span>
  </button>
  {#if p.git?.account}<p class="muted">Agentes já abertos passam a usar a nova conta no git; para o comando gh, reinicie a sessão.</p>{/if}
  <div class="actions">
    <button class="btn" onclick={() => done(false)}>Cancelar</button>
    <button class="btn" class:primary={!gh.accounts.length} onclick={add}>{gh.accounts.length ? 'Conectar outra conta' : 'Entrar com o GitHub'}</button>
  </div>
</div>

<style>
  .opt {
    display: flex; align-items: center; gap: 12px; width: 100%; padding: 10px 12px; text-align: left;
    border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--surface-2);
    transition: background-color 120ms ease, border-color 120ms ease;
  }
  .opt:hover { background: var(--surface-3); border-color: var(--border-strong); }
  .opt.on { border-color: color-mix(in srgb, var(--blood-500) 60%, transparent); background: var(--blood-900); }
</style>
