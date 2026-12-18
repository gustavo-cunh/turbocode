<script lang="ts">
  import { open } from '@tauri-apps/plugin-dialog'
  import { gh } from '../../stores/github.svelte'
  import { tip, w } from '../../stores/text.svelte'
  import type { Repo } from '../../stores/types'

  let { repo, account, parent, done }: { repo: Repo; account: number; parent: string | null; done: () => void } = $props()
  const login = gh.accounts.find((a) => a.id === account)?.login ?? ''
  // svelte-ignore state_referenced_locally
  let dir = $state(`${gh.state?.projectsDir}\\${login}\\${repo.name}`)
  let shallow = $state(false)
  let branch = $state('')

  async function browse() {
    const path = await open({ directory: true, title: 'Onde salvar o projeto?' })
    if (typeof path === 'string') dir = `${path.replace(/\\$/, '')}\\${repo.name}`
  }
  function start(e: Event) {
    e.preventDefault()
    void gh.download({ repo, account, parent, dir: dir.trim(), branch: branch.trim(), shallow })
    done()
  }
</script>

<form onsubmit={start}>
  <div>
    <h3>Baixar {repo.name}</h3>
    <p class="muted">Uma cópia do projeto vem para o seu computador. O que está no GitHub não muda.</p>
  </div>
  <label class="f">Salvar em
    <span class="row"><input class="field" bind:value={dir} required spellcheck="false" /><button type="button" class="btn" onclick={browse}>Escolher…</button></span>
  </label>
  <details>
    <summary>Opções avançadas</summary>
    <div class="stack">
      <label class="c"><input type="checkbox" bind:checked={shallow} /><span>Baixar só o estado atual<br /><span class="muted">Mais rápido em projetos grandes, mas sem o histórico antigo (clone raso).</span></span></label>
      <label class="f">{w('line')} (vazio = {repo.defaultBranch || 'a principal'})<input class="field" bind:value={branch} spellcheck="false" /></label>
    </div>
  </details>
  <div class="actions">
    <button type="button" class="btn" onclick={done}>Cancelar</button>
    <button class="btn primary" title={tip('clone')} disabled={!dir.trim()}>{w('clone')}</button>
  </div>
</form>
