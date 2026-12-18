<script lang="ts">
  import { github } from '../../stores/api'
  import { gh } from '../../stores/github.svelte'
  import type { GhAccount } from '../../stores/types'
  import Avatar from './Avatar.svelte'

  let { account, title, text, label, done }: {
    account: GhAccount; title: string; text: string; label: string; done: (a: GhAccount | null) => void
  } = $props()
  // svelte-ignore state_referenced_locally
  let a = $state({ ...account })

  async function save(e: Event) {
    e.preventDefault()
    const next = { ...a, nick: a.nick.trim() || a.login, name: a.name.trim(), email: a.email.trim() }
    if ((await gh.run(() => github.updateAccount(next).then(() => true))) !== true) return
    await gh.load()
    done(next)
  }
</script>

<form onsubmit={save}>
  <div class="row top"><Avatar {a} size={44} /><div><h3>{title}</h3><p class="muted">{text}</p></div></div>
  <label class="f">Apelido da conta, para você reconhecê-la<input class="field" bind:value={a.nick} placeholder="Pessoal, Trabalho…" /></label>
  <label class="f">Nome nas versões<input class="field" bind:value={a.name} required /></label>
  <label class="f">E-mail nas versões<input class="field" type="email" bind:value={a.email} required />
    <span class="muted small">Ele fica visível no histórico do projeto. O endereço "noreply" do GitHub esconde o seu de verdade.</span></label>
  <div class="actions">
    <button type="button" class="btn" onclick={() => done(null)}>Deixar como está</button>
    <button class="btn primary">{label}</button>
  </div>
</form>

<style>
  .top { gap: 12px; }
  .small { font-size: 12px; }
</style>
