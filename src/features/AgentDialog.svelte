<script lang="ts">
  import { openPath, openUrl } from '@tauri-apps/plugin-opener'
  import { app, TERMINAL } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import { attempt, confirm, prompt, toast, ui } from '../stores/ui.svelte'
  import type { Profile } from '../stores/types'
  import Icon from '../ui/Icon.svelte'

  const a = $derived(ui.agentDialog ? app.agent(ui.agentDialog) : undefined)
  const det = $derived(a && app.detected[a.id])
  const colors = ['#e11d2e', '#e3a008', '#3fb950', '#d97757', '#c08497', '#a1a1aa']
  let shell = $state('')
  let registered = $state(false)
  let view = $state('chat')

  $effect(() => {
    if (!a) return
    const { id, shell: fallback } = a
    void api.setting(`shell:${id}`).then((s) => (shell = s ?? fallback))
    void api.setting(`view:${id}`).then((s) => (view = s ?? 'chat'))
    void api.setting(`mcp.registered:${id}`).then((s) => (registered = s === '1'))
  })

  const close = () => (ui.agentDialog = null)
  const modal = (el: HTMLDialogElement) => el.showModal()
  const ok = async (job: Promise<unknown>) => (await attempt(job.then(() => true))) === true

  async function add() {
    if (!a) return
    const { id } = a
    const name = await prompt(`Nova conta de ${a.name}`, '', 'Pessoal, Trabalho…')
    if (!name) return
    const color = colors[app.profiles.filter((p) => p.agentId === id).length % colors.length]
    const created = await attempt(api.createProfile(id, name, color))
    if (created) app.profiles.push(created)
  }

  const edit = (id: string) => app.profiles.find((p) => p.id === id)

  async function update(id: string, change: Partial<Profile>) {
    const p = edit(id)
    if (p && (await ok(api.updateProfile({ ...p, ...change })))) Object.assign(p, change)
  }

  async function rename(id: string) {
    const name = await prompt('Nome da conta', edit(id)?.name)
    if (name) await update(id, { name })
  }

  async function remove(id: string) {
    const p = edit(id)
    if (!p) return
    if (app.projects.some((w) => w.sessions.some((s) => s.profileId === id && w.running(s)))) {
      return toast('Esta conta está em uso por uma sessão em execução.', true)
    }
    const sure = await confirm(
      `Remover a conta "${p.name}"?`,
      `Ela some do app, mas a pasta com o login e as conversas continua em ${p.dir}. Apague-a pelo Explorador se quiser.`,
      'Remover conta',
      true,
    )
    if (!sure || !(await ok(api.removeProfile(id)))) return
    app.profiles = app.profiles.filter((x) => x.id !== id)
    await app.loadActive()
  }

  function login(profileId: string, name: string) {
    const w = app.current
    if (!a || !w) return toast('Abra um projeto primeiro: o login acontece num terminal.', true)
    const { id, login } = a
    close()
    void w.create(id, { profileId, title: `Login ${name}`, mode: 'login', beside: true })
    if (login.hint) toast(login.hint)
  }

  async function install(cmd: string) {
    const w = app.current
    if (!w) return toast('Abra um projeto primeiro: o comando vai para um terminal.', true)
    close()
    const s = await w.create(TERMINAL, { shell: 'powershell' })
    if (!s) return
    // Só escreve o comando; quem aperta Enter é o usuário.
    setTimeout(() => void attempt(api.sessionInput(s.id, cmd)), 1500)
    toast('Confira o comando no terminal e aperte Enter. Depois, verifique as instalações de novo.')
  }

  async function register() {
    if (!a) return
    const { id, name } = a
    const sure = await confirm(
      `Registrar no ${name}?`,
      `Isto adiciona o servidor "editorpromax" à configuração global do ${name}. Fora do app ele não oferece nenhuma ferramenta.`,
      'Registrar',
    )
    if (sure && (await ok(api.registerMcp(id)))) registered = true
  }
</script>

{#if a}
  {#key a.id}
    <dialog use:modal onclose={close} aria-label="Configurar {a.name}">
      <div class="top">
        <h2 class="grow">{a.name}</h2>
        <button class="ib" aria-label="Fechar" onclick={close}><Icon name="close" /></button>
      </div>

      {#if det?.path}
        <p class="muted path">{det.version ?? 'Versão desconhecida'}<br />{det.path}</p>
      {:else}
        <h3>Instalação</h3>
        <p>O comando <code>{a.command}</code> não foi encontrado no PATH.</p>
        {#each a.install.commands as c}
          <div class="cmd"><code class="grow">{c}</code><button class="btn" onclick={() => install(c)}>Levar ao terminal</button></div>
        {/each}
      {/if}
      {#if a.install.notes}<p class="muted">{a.install.notes}</p>{/if}
      {#if a.install.docs}<button class="link" onclick={() => openUrl(a.install.docs)}>Documentação oficial</button>{/if}

      <h3>Contas</h3>
      {#if app.multiAccount(a)}
        {#each app.profilesOf(a.id) as p (p.id)}
          <div class="acc">
            {#if p.id === 'default'}
              <span class="sw" style:background={p.color}></span>
            {:else}
              <input type="color" value={p.color} aria-label="Cor de {p.name}" onchange={(e) => update(p.id, { color: e.currentTarget.value })} />
            {/if}
            <span class="grow ell">{p.name}{#if p.id === 'default'}{' '}<span class="muted">(a que a CLI já usa fora do app)</span>{/if}</span>
            {#if det?.path}<button class="btn" onclick={() => login(p.id, p.name)}>Fazer login</button>{/if}
            {#if p.id !== 'default'}
              <button class="ib" aria-label="Renomear {p.name}" onclick={() => rename(p.id)}><Icon name="edit" size={14} /></button>
              <button class="ib" aria-label="Remover {p.name}" onclick={() => remove(p.id)}><Icon name="trash" size={14} /></button>
            {/if}
          </div>
        {/each}
        <button class="btn" onclick={add}>Adicionar conta</button>
        <p class="muted">Cada conta tem sua própria pasta, e o login é feito na CLI. O app não lê nem guarda senhas ou tokens. Uma conta nova começa sem as configurações da sua conta do sistema.</p>
      {:else}
        <div class="acc">
          <span class="grow">Conta única</span>
          {#if det?.path}<button class="btn" onclick={() => login('default', a.name)}>Fazer login</button>{/if}
        </div>
      {/if}
      {#if a.profile.note}<p class="muted">{a.profile.note}</p>{/if}

      <h3>Como abrir novas sessões</h3>
      {#if a.chat}
        <select class="field" bind:value={view} aria-label="Como abrir" onchange={() => api.setSetting(`view:${a.id}`, view)}>
          <option value="chat">Chat</option>
          <option value="terminal">Terminal</option>
        </select>
        <p class="muted">Dá para trocar a qualquer momento pelo botão no topo da sessão, sem perder a conversa.</p>
      {:else}
        <p class="muted">Este agente só abre no terminal.</p>
      {/if}

      <h3>Shell do terminal</h3>
      <select class="field" bind:value={shell} aria-label="Shell" onchange={() => api.setSetting(`shell:${a.id}`, shell)}>
        {#each app.shells as s}<option value={s.id} disabled={!s.available}>{s.name}{s.available ? '' : ` (${s.note})`}</option>{/each}
      </select>

      {#if a.mcp.register.length}
        <h3>Conversa com outros agentes</h3>
        <p class="muted">{a.mcp.note}</p>
        <button class="btn" disabled={registered || !det?.path} onclick={register}>{registered ? 'Registrado' : 'Registrar servidor MCP'}</button>
      {/if}

      <button class="link foot" onclick={async () => ok(openPath(await api.agentsDir()))}>Abrir a pasta de agentes personalizados</button>
    </dialog>
  {/key}
{/if}

<style>
  dialog {
    width: min(560px, 94vw); max-height: 86vh; overflow: auto; padding: 20px 22px; color: var(--text); background: var(--surface-1);
    border: 1px solid var(--border-strong); border-radius: var(--radius-card); box-shadow: var(--shadow-modal);
  }
  dialog::backdrop { background: var(--backdrop); backdrop-filter: blur(4px); }
  .top { display: flex; align-items: center; margin-bottom: 4px; }
  h2 { font-size: 16px; font-weight: 600; letter-spacing: -0.02em; }
  h3 { margin: 18px 0 8px; font-family: var(--font-mono); font-size: 10.5px; font-weight: 600; letter-spacing: 0.12em; text-transform: uppercase; color: var(--text-3); }
  p { margin: 6px 0; color: var(--text-2); }
  .path { font-family: var(--font-mono); font-size: 11.5px; overflow-wrap: anywhere; user-select: text; }
  code { font-family: var(--font-mono); font-size: 12px; user-select: text; }
  .cmd { display: flex; align-items: center; gap: 8px; padding: 7px 7px 7px 11px; margin: 6px 0; background: var(--code-bg); border: 1px solid var(--border); border-radius: var(--radius-control); }
  .acc { display: flex; align-items: center; gap: 8px; min-height: 36px; }
  .acc + .btn { margin: 4px 0 6px; }
  .sw { width: 10px; height: 10px; margin: 0 3px; border-radius: 50%; }
  input[type='color'] { width: 18px; height: 18px; padding: 0; border: 0; background: none; }
  .link { color: var(--blood-400); text-decoration: underline; text-underline-offset: 2px; font-size: 12.5px; }
  .foot { display: block; margin-top: 20px; }
</style>
