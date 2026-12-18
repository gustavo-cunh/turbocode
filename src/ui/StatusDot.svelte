<script lang="ts">
  import type { Status } from '../stores/types'
  let { status }: { status: Status } = $props()
  const labels: Record<Status, string> = {
    idle: 'Ocioso', working: 'Trabalhando', awaiting: 'Aguardando você', error: 'Encerrado com erro', exited: 'Encerrado',
  }
</script>

<span class="dot {status}" title={labels[status]} role="img" aria-label={labels[status]}></span>

<style>
  :global(.dot) { width: 7px; height: 7px; border-radius: 50%; flex: none; display: inline-block; }
  :global(.dot.idle) { background: var(--text-3); }
  :global(.dot.working) { background: var(--blood-500); box-shadow: var(--glow-red); animation: pulse 1.6s ease-in-out infinite; }
  :global(.dot.awaiting) { background: var(--warn); box-shadow: 0 0 0 3px var(--warn-bg); }
  :global(.dot.error) { background: var(--down); }
  :global(.dot.exited) { border: 1.5px solid var(--text-3); }
  @keyframes -global-pulse { 50% { opacity: 0.35; } }
</style>