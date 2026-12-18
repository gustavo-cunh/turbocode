<script lang="ts">
  import { dismiss, ui } from '../stores/ui.svelte'
  import Icon from './Icon.svelte'

  const dialog = $derived(ui.dialogs[0])

  function close(value: string | null) {
    const d = ui.dialogs.shift()
    d?.resolve({ value, input: d.input?.value ?? '' })
  }
  function modal(el: HTMLDialogElement) {
    el.showModal()
    el.querySelector<HTMLElement>('input, .primary')?.focus()
    el.querySelector('input')?.select()
  }
  function place(el: HTMLElement) {
    const m = ui.menu!
    const r = el.getBoundingClientRect()
    el.style.left = `${Math.max(4, Math.min(m.x, innerWidth - r.width - 6))}px`
    el.style.top = `${Math.max(4, Math.min(m.y, innerHeight - r.height - 6))}px`
    el.querySelector('button')?.focus()
  }
  function menuKeys(e: KeyboardEvent) {
    if (e.key === 'Escape') ui.menu = null
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
    e.preventDefault()
    const all = [...(e.currentTarget as HTMLElement).querySelectorAll('button')]
    const i = all.indexOf(document.activeElement as HTMLButtonElement)
    all[(i + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length]?.focus()
  }
</script>

{#if ui.menu}
  {#key ui.menu}
    <div class="veil" role="presentation" onmousedown={() => (ui.menu = null)} oncontextmenu={() => (ui.menu = null)}></div>
    <div class="menu" role="menu" tabindex="-1" use:place onkeydown={menuKeys}>
      {#each ui.menu.items as it}
        {#if it.separator}
          <hr />
        {:else}
          <button role="menuitem" class:danger={it.danger} onclick={() => { ui.menu = null; it.run?.() }}>
            <span class="mark">{#if it.checked}<Icon name="check" size={14} />{/if}</span>
            {#if it.color}<span class="sw" style:background={it.color}></span>{/if}
            <span class="grow">{it.label}</span>
            {#if it.hint}<span class="muted">{it.hint}</span>{/if}
          </button>
        {/if}
      {/each}
    </div>
  {/key}
{/if}

{#if dialog}
  {#key dialog}
    <dialog use:modal oncancel={(e) => { e.preventDefault(); close(null) }}>
      <form onsubmit={(e) => { e.preventDefault(); close(dialog.choices.find((c) => c.kind === 'primary')?.value ?? null) }}>
        <h3>{dialog.title}</h3>
        {#if dialog.text}<p>{dialog.text}</p>{/if}
        {#if dialog.detail}<pre>{dialog.detail}</pre>{/if}
        {#if dialog.more}<details><summary>Ver detalhes</summary><pre>{dialog.more}</pre></details>{/if}
        {#if dialog.input}
          <input class="field" bind:value={dialog.input.value} placeholder={dialog.input.placeholder} aria-label={dialog.title} />
        {/if}
        <div class="actions">
          <button type="button" class="btn" onclick={() => close(null)}>{dialog.cancel ?? 'Cancelar'}</button>
          {#each dialog.choices as c}
            <button type={c.kind === 'primary' ? 'submit' : 'button'} class="btn {c.kind ?? ''}"
              onclick={(e) => { e.preventDefault(); close(c.value) }}>{c.label}</button>
          {/each}
        </div>
      </form>
    </dialog>
  {/key}
{/if}

<div class="toasts" aria-live="polite">
  {#each ui.toasts as t (t.id)}
    <div class="toast" class:bad={t.bad}>
      <span class="grow">{t.text}</span>
      <button class="ib" aria-label="Dispensar" onclick={() => dismiss(t.id)}><Icon name="close" size={13} /></button>
    </div>
  {/each}
</div>

<style>
  .veil { position: fixed; inset: 0; z-index: 50; }
  .menu {
    position: fixed; z-index: 51; min-width: 210px; max-width: 360px; max-height: 80vh; overflow: auto; padding: 4px;
    background: var(--surface-2); border: 1px solid var(--border-strong); border-radius: var(--radius-card); box-shadow: var(--shadow-pop);
  }
  .menu button {
    display: flex; align-items: center; gap: 7px; width: 100%; padding: 6px 10px 6px 6px;
    border-radius: 6px; text-align: left; font-size: 12.5px; color: var(--text-2);
    transition: background-color 120ms ease, color 120ms ease;
  }
  .menu button:hover, .menu button:focus { background: var(--surface-3); color: var(--text); outline: none; }
  .menu .danger { color: var(--down); }
  .menu .danger:hover, .menu .danger:focus { background: var(--down-bg); color: var(--down); }
  .mark { width: 16px; display: grid; place-items: center; color: var(--blood-400); }
  .sw { width: 8px; height: 8px; border-radius: 50%; }
  hr { border: 0; border-top: 1px solid var(--border); margin: 4px 0; }
  dialog {
    width: min(480px, 92vw); padding: 20px; color: var(--text); background: var(--surface-1);
    border: 1px solid var(--border-strong); border-radius: var(--radius-card); box-shadow: var(--shadow-modal);
  }
  dialog::backdrop { background: var(--backdrop); backdrop-filter: blur(4px); }
  h3 { font-size: 15px; font-weight: 600; letter-spacing: -0.015em; margin-bottom: 8px; overflow-wrap: anywhere; }
  p { color: var(--text-2); margin-bottom: 12px; }
  pre {
    max-height: 220px; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; padding: 10px 12px; margin: 0 0 12px;
    background: var(--code-bg); border: 1px solid var(--border); border-radius: var(--radius-control);
    font: 12px/1.5 var(--font-mono); user-select: text;
  }
  summary { color: var(--text-3); margin-bottom: 8px; cursor: pointer; }
  .actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-top: 16px; }
  .toasts { position: fixed; right: 14px; bottom: 14px; z-index: 60; display: grid; gap: 8px; width: min(400px, 80vw); }
  .toast {
    display: flex; align-items: flex-start; gap: 8px; padding: 10px 8px 10px 13px; background: var(--surface-2);
    border: 1px solid var(--border-strong); border-radius: var(--radius-card); box-shadow: var(--shadow-pop);
    user-select: text; overflow-wrap: anywhere; font-size: 12.5px;
  }
  .toast.bad { border-color: var(--down-border); background: var(--surface-1); box-shadow: inset 3px 0 0 var(--down), var(--shadow-pop); }
</style>