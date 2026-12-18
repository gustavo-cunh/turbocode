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
        {#if dialog.input}
          <input class="field" bind:value={dialog.input.value} placeholder={dialog.input.placeholder} aria-label={dialog.title} />
        {/if}
        <div class="actions">
          <button type="button" class="btn" onclick={() => close(null)}>Cancelar</button>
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
    position: fixed; z-index: 51; min-width: 200px; max-width: 360px; max-height: 80vh; overflow: auto; padding: 4px;
    background: var(--raised); border: 1px solid #3b424a; border-radius: 7px; box-shadow: 0 10px 30px #0008;
  }
  .menu button { display: flex; align-items: center; gap: 7px; width: 100%; padding: 5px 10px 5px 4px; border-radius: 4px; text-align: left; }
  .menu button:hover, .menu button:focus { background: #343b43; outline: none; }
  .menu .danger { color: var(--bad); }
  .mark { width: 16px; display: grid; color: var(--accent); }
  .sw { width: 9px; height: 9px; border-radius: 50%; }
  hr { border: 0; border-top: 1px solid var(--line); margin: 4px 0; }
  dialog {
    width: min(480px, 92vw); padding: 20px; color: var(--text); background: var(--raised);
    border: 1px solid #3b424a; border-radius: 10px; box-shadow: 0 20px 60px #000a;
  }
  dialog::backdrop { background: #0a0b0c99; }
  h3 { font-size: 15px; margin-bottom: 8px; overflow-wrap: anywhere; }
  p { color: #b9c0c8; margin-bottom: 12px; }
  pre {
    max-height: 220px; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; padding: 10px; margin: 0 0 12px;
    background: var(--bg); border-radius: 6px; font: 12px/1.5 var(--mono); user-select: text;
  }
  .actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-top: 16px; }
  .toasts { position: fixed; right: 14px; bottom: 14px; z-index: 60; display: grid; gap: 8px; width: min(400px, 80vw); }
  .toast {
    display: flex; align-items: flex-start; gap: 8px; padding: 9px 8px 9px 12px; background: var(--raised);
    border: 1px solid #3b424a; border-radius: 7px; box-shadow: 0 8px 24px #0007; user-select: text; overflow-wrap: anywhere;
  }
  .toast.bad { border-color: #8c4641; }
</style>