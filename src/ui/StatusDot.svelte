<script lang="ts">
  import type { Status } from '../stores/types'
  let { status }: { status: Status } = $props()
  const labels: Record<Status, string> = {
    idle: 'Ocioso', working: 'Trabalhando', awaiting: 'Aguardando você', error: 'Encerrado com erro', exited: 'Encerrado',
  }
</script>

<span class="dot {status}" title={labels[status]} role="img" aria-label={labels[status]}></span>

<style>
  :global(.dot) { width: 8px; height: 8px; border-radius: 50%; flex: none; display: inline-block; }
  :global(.dot.idle) { background: #77818c; }
  :global(.dot.working) { background: var(--accent); animation: pulse 1.2s ease-in-out infinite; }
  :global(.dot.awaiting) { background: var(--wait); box-shadow: 0 0 0 3px #e3b05b33; }
  :global(.dot.error) { background: var(--bad); }
  :global(.dot.exited) { border: 1.5px solid #5d6670; }
  @keyframes -global-pulse { 50% { opacity: 0.35; } }
</style>