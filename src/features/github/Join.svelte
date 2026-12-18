<script lang="ts">
  // Assistente de duas perguntas: em que sentido, e com qual linha.
  import { onMount } from 'svelte'
  import type { Project } from '../../stores/app.svelte'
  import { gh } from '../../stores/github.svelte'
  import { mode, tip, w } from '../../stores/text.svelte'
  import type { Lines } from '../../stores/types'

  let { p, done }: { p: Project; done: () => void } = $props()
  let lines = $state<Lines | null>(null)
  let way = $state<'in' | 'out' | null>(null)
  let other = $state('')
  const choices = $derived(lines ? [...lines.local.filter((l) => l !== lines!.current), ...(way === 'in' ? lines.remote : [])] : [])

  onMount(async () => {
    lines = (await gh.run(() => p.fs.lines.list(), p)) ?? null
    if (!lines) done()
  })

  async function join(e: Event) {
    e.preventDefault()
    const { current } = lines!
    const [from, to] = way === 'in' ? [other, current] : [current, other]
    done()
    if (way === 'out' && !(await p.act('join', () => p.fs.lines.change(to, false, false)))) return
    await p.act('join', () => p.fs.lines.join(from), `As versões de "${from}" agora estão em "${to}".`)
  }
</script>

{#if lines}
  <form onsubmit={join}>
    <div><h3 title={tip('join')}>{w('join')}{mode.advanced ? '' : ' (merge)'}</h3><p class="muted">Você está em <b>{lines.current}</b>.</p></div>
    {#if !lines.local.some((l) => l !== lines!.current) && !lines.remote.length}
      <p>Este projeto só tem uma linha de trabalho, então não há o que juntar.</p>
    {:else}
      <p>1. O que você quer fazer?</p>
      <label class="c"><input type="radio" bind:group={way} value="in" onchange={() => (other = '')} /><span>Trazer para cá o que foi feito em outra linha</span></label>
      <label class="c"><input type="radio" bind:group={way} value="out" onchange={() => (other = '')} /><span>Levar o que fiz em {lines.current} para outra linha</span></label>
      {#if way}
        <label class="f">2. {way === 'in' ? 'De qual linha?' : 'Para qual linha?'}
          <select class="field" bind:value={other}><option value="" disabled>Escolha…</option>{#each choices as l}<option value={l}>{l}</option>{/each}</select></label>
      {/if}
      {#if other}
        <p class="muted">{way === 'in'
          ? `"${lines.current}" passa a ter também as versões de "${other}". "${other}" não muda.`
          : `Você vai para "${other}", que passa a ter também as versões de "${lines.current}". "${lines.current}" não muda.`}</p>
      {/if}
    {/if}
    <div class="actions">
      <button type="button" class="btn" onclick={done}>{choices.length || !way ? 'Cancelar' : 'Fechar'}</button>
      <button class="btn primary" disabled={!other || !!p.busy}>Juntar</button>
    </div>
  </form>
{/if}
