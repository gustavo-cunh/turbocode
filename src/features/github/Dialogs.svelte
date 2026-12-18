<script lang="ts">
  // Janelas do módulo. Cada uma fecha chamando `done` do pedido que a abriu.
  import { gh } from '../../stores/github.svelte'
  import Accounts from './Accounts.svelte'
  import ChooseAccount from './ChooseAccount.svelte'
  import Download from './Download.svelte'
  import Join from './Join.svelte'
  import Login from './Login.svelte'
  import Publish from './Publish.svelte'

  function close() {
    const m = gh.modal
    if (!m) return
    if (m.kind === 'login') m.done(null)
    else if (m.kind === 'account' || m.kind === 'publish') m.done(false)
    else m.done()
  }
  const open = (el: HTMLDialogElement) => el.showModal()
</script>

{#if gh.modal}
  {#key gh.modal}
    {@const m = gh.modal}
    <dialog use:open oncancel={(e) => { e.preventDefault(); close() }}>
      {#if m.kind === 'login'}<Login setup={m.setup} done={m.done} />
      {:else if m.kind === 'accounts'}<Accounts done={m.done} />
      {:else if m.kind === 'account'}<ChooseAccount p={m.p} done={m.done} />
      {:else if m.kind === 'publish'}<Publish p={m.p} done={m.done} />
      {:else if m.kind === 'join'}<Join p={m.p} done={m.done} />
      {:else}<Download repo={m.repo} account={m.account} parent={m.parent} done={m.done} />{/if}
    </dialog>
  {/key}
{/if}

<style>
  dialog {
    width: min(500px, 94vw); max-height: 90vh; overflow: auto; padding: 22px; color: var(--text); background: var(--surface-1);
    border: 1px solid var(--border-strong); border-radius: var(--radius-card); box-shadow: var(--shadow-modal);
  }
  dialog::backdrop { background: var(--backdrop); backdrop-filter: blur(4px); }
  dialog :global(h3) { font-size: 15px; font-weight: 600; letter-spacing: -0.015em; margin-bottom: 6px; overflow-wrap: anywhere; }
  dialog :global(form), dialog :global(.stack) { display: grid; gap: 12px; }
  dialog :global(label.f) { display: grid; gap: 4px; }
  dialog :global(label.c) { display: flex; gap: 8px; align-items: flex-start; }
  dialog :global(label.c input) { margin: 3px 0 0; accent-color: var(--blood-500); }
  dialog :global(.actions) { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-top: 8px; }
  dialog :global(summary) { color: var(--text-3); cursor: pointer; }
  dialog :global(details[open] summary) { margin-bottom: 10px; }
</style>
