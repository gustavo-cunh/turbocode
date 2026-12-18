<script lang="ts">
  import type { Project } from '../stores/app.svelte'
  import { api } from '../stores/api'
  import type { ProcessInfo } from '../stores/types'
  import { attempt, confirm, toast } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'

  let { p }: { p: Project } = $props()

  let list = $state<ProcessInfo[]>([])
  let loading = $state(true)
  let onlyProject = $state(false)

  const shown = $derived(onlyProject ? list.filter((x) => x.workspaceId === p.ws.id) : list)

  async function refresh() {
    const r = await attempt(api.listProcesses(p.ws.id))
    if (r) list = r
    loading = false
  }

  $effect(() => {
    void p.ws.id
    void refresh()
    const t = setInterval(() => void refresh(), 4000)
    return () => clearInterval(t)
  })

  async function stop(pr: ProcessInfo) {
    const ok = await confirm(
      `Parar ${pr.name} (PID ${pr.pid})?`,
      pr.port ? `O servidor na porta :${pr.port} e seus subprocessos serão encerrados.` : 'O processo e seus subprocessos serão encerrados.',
      'Parar processo',
      true,
    )
    if (!ok) return
    if ((await attempt(api.killProcess(pr.pid).then(() => true))) === true) {
      toast(`Processo ${pr.pid} encerrado.`)
      await refresh()
    }
  }
</script>

<div class="bar">
  <label class="chk">
    <input type="checkbox" bind:checked={onlyProject} /> Só processos deste projeto
  </label>
  <span class="grow"></span>
  <span class="kicker tnum">{shown.length} ativos</span>
  <button class="ib" aria-label="Atualizar processos" title="Atualizar" onclick={refresh}><Icon name="refresh" size={14} /></button>
</div>

<div class="scroll">
  {#if shown.length}
    <table>
      <thead>
        <tr>
          <th class="kicker">Porta</th>
          <th class="kicker">Processo</th>
          <th class="kicker">PID</th>
          <th class="kicker">RAM</th>
          <th class="kicker">Comando</th>
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each shown as pr (`${pr.pid}:${pr.port ?? 0}`)}
          <tr>
            <td class="tnum">
              {#if pr.port}
                <span class="pill ok">:{pr.port}</span>
              {:else}
                <span class="muted">—</span>
              {/if}
            </td>
            <td class="name">
              <strong>{pr.name}</strong>
              {#if pr.workspaceId === p.ws.id}<span class="pill">projeto</span>{/if}
            </td>
            <td class="tnum muted">{pr.pid}</td>
            <td class="tnum muted">{pr.memoryMb} MB</td>
            <td class="cmd ell" title={pr.command}>{pr.command}</td>
            <td class="acts">
              {#if pr.port}
                <button class="btn tiny" title="Abrir no Preview integrado" onclick={() => p.openPreview(`http://localhost:${pr.port}`)}>
                  Preview
                </button>
              {/if}
              <button class="btn danger tiny" onclick={() => stop(pr)}>Parar</button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else if loading}
    <p class="empty">Verificando portas e processos em execução…</p>
  {:else}
    <p class="empty">Nenhum servidor ou porta local em execução detectado.</p>
  {/if}
</div>

<style>
  .bar {
    display: flex; align-items: center; gap: 8px; padding: 6px 12px;
    border-bottom: 1px solid var(--border); background: var(--surface-1);
  }
  .chk { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--text-2); }
  .chk input { accent-color: var(--blood-500); }
  table { width: 100%; border-collapse: collapse; font-size: 12.5px; }
  th { text-align: left; padding: 6px 10px; background: var(--surface-2); border-bottom: 1px solid var(--border); font-weight: 500; }
  td { padding: 6px 10px; border-bottom: 1px solid var(--border); vertical-align: middle; }
  tr:hover td { background: var(--surface-2); }
  .name { display: flex; align-items: center; gap: 6px; white-space: nowrap; }
  .cmd { max-width: 340px; font-family: var(--font-mono); font-size: 11.5px; color: var(--text-3); }
  .acts { display: flex; justify-content: flex-end; gap: 6px; white-space: nowrap; }
  .tiny { padding: 3px 8px; font-size: 11px; }
</style>
