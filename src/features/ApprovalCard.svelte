<script lang="ts">
  import type { Answer, Approval } from '../stores/types'
  import DiffLines from '../ui/DiffLines.svelte'
  import Markdown from '../ui/Markdown.svelte'

  let { a, short, onanswer, onfile }: { a: Approval; short: (p: string) => string; onanswer: (r: Answer) => void; onfile: (p: string) => void } = $props()

  /** Opções marcadas e texto livre, por pergunta. */
  let picked = $state<Record<string, string[]>>({})
  let free = $state<Record<string, string>>({})
  const value = (id: string) => [...(picked[id] ?? []), ...(free[id]?.trim() ? [free[id].trim()] : [])].join(', ')
  const complete = $derived(a.questions.every((q) => value(q.id)))

  const reply = (optionId: string, answers: Record<string, string> = {}) =>
    onanswer({ approvalId: a.id, optionId, answers, note: '' })

  function pick(id: string, v: string, multi: boolean) {
    const now = picked[id] ?? []
    picked[id] = now.includes(v) ? now.filter((x) => x !== v) : multi ? [...now, v] : [v]
    if (!multi) free[id] = ''
  }
</script>

<section class="card" aria-label={a.title}>
  <h3>{a.title}</h3>
  {#if a.diffs.length}
    <div class="diffs">{#each a.diffs as d}<DiffLines d={{ ...d, path: short(d.path) }} {onfile} />{/each}</div>
  {/if}
  {#if a.detail && a.options.some((o) => o.label.includes('plano'))}
    <div class="plan"><Markdown text={a.detail} {onfile} /></div>
  {:else if a.detail}
    <pre>{a.detail}</pre>
  {/if}

  {#each a.questions as q (q.id)}
    <fieldset>
      <legend>{q.text}</legend>
      {#each q.choices as c (c.value)}
        <button class="choice" class:on={picked[q.id]?.includes(c.value)} aria-pressed={!!picked[q.id]?.includes(c.value)}
          onclick={() => pick(q.id, c.value, q.multi)}>
          <b>{c.name}</b>{#if c.description}<span class="muted">{c.description}</span>{/if}
        </button>
      {/each}
      <input class="field" placeholder={q.choices.length ? 'Outra resposta' : 'Sua resposta'} aria-label="Resposta livre: {q.text}"
        bind:value={free[q.id]} oninput={() => !q.multi && (picked[q.id] = [])} />
    </fieldset>
  {/each}

  <div class="row acts">
    {#if a.questions.length}
      <button class="btn" onclick={() => reply('deny')}>Não responder</button>
      <button class="btn primary" disabled={!complete}
        onclick={() => reply('allow', Object.fromEntries(a.questions.map((q) => [q.id, value(q.id)])))}>Responder</button>
    {:else}
      {#each [...a.options].reverse() as o (o.id)}
        <button class="btn" class:primary={o.kind === 'allow'} onclick={() => reply(o.id)}>{o.label}</button>
      {/each}
    {/if}
  </div>
</section>

<style>
  .card {
    border: 1px solid var(--warn-border);
    border-left: 3px solid var(--warn);
    border-radius: var(--radius-card);
    background: var(--surface-1);
    padding: 12px 14px;
  }
  h3 { font-size: 13.5px; font-weight: 600; letter-spacing: -0.01em; overflow-wrap: anywhere; }
  pre {
    margin: 8px 0 0; padding: 8px 10px; max-height: 200px; overflow: auto;
    background: var(--code-bg); border: 1px solid var(--border); border-radius: var(--radius-control);
    font: 12px/1.5 var(--font-mono); white-space: pre-wrap; overflow-wrap: anywhere; user-select: text;
  }
  .plan { margin-top: 8px; max-height: 46vh; overflow: auto; }
  .diffs { margin: 8px 0 0; border: 1px solid var(--border); border-radius: var(--radius-control); overflow: hidden; }
  fieldset { border: 0; margin: 10px 0 0; padding: 0; display: grid; gap: 6px; }
  legend { padding: 0; margin-bottom: 6px; font-weight: 500; }
  .choice {
    display: grid; text-align: left; padding: 8px 10px;
    border: 1px solid var(--border); border-radius: var(--radius-control); background: var(--surface-2);
    transition: border-color 140ms ease, background-color 140ms ease;
  }
  .choice:hover { background: var(--surface-3); border-color: var(--border-strong); }
  .choice.on { border-color: color-mix(in srgb, var(--blood-500) 60%, transparent); background: var(--blood-900); }
  .choice b { font-weight: 600; }
  .acts { justify-content: flex-end; flex-wrap: wrap; margin-top: 12px; }
</style>
