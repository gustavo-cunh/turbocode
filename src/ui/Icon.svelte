<script lang="ts" module>
  const paths = {
    agents: 'M4 5h16v11H4zM8 20h8M12 16v4M8 9l2 2-2 2M13 13h3',
    files: 'M6 3h8l4 4v14H6zM14 3v4h4',
    search: 'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l5 5',
    git: 'M7 4v12M7 16a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM17 4a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM17 8c0 5-5 4-10 8',
    history: 'M4 12a8 8 0 1 0 3-6M4 4v4h4M12 8v4l3 2',
    plus: 'M12 5v14M5 12h14',
    close: 'M6 6l12 12M18 6L6 18',
    split: 'M4 5h16v14H4zM12 5v14',
    stop: 'M7 7h10v10H7z',
    play: 'M8 5l11 7-11 7z',
    trash: 'M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13',
    chevron: 'M9 6l6 6-6 6',
    down: 'M6 9l6 6 6-6',
    gear: 'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.2 2.2M16.2 16.2l2.2 2.2M5.6 18.4l2.2-2.2M16.2 7.8l2.2-2.2',
    refresh: 'M20 12a8 8 0 1 1-2.5-5.8M20 4v4h-4',
    check: 'M5 12l5 5 9-10',
    undo: 'M9 14l-5-5 5-5M4 9h10a6 6 0 0 1 0 12h-3',
    minus: 'M5 12h14',
    max: 'M6 6h12v12H6z',
    terminal: 'M4 5h16v14H4zM8 10l2 2-2 2M13 14h3',
    chat: 'M4 5h16v11H10l-4 4v-4H4z',
    folder: 'M3 6h6l2 2h10v11H3z',
    up: 'M12 19V5M6 11l6-6 6 6',
    arrowdown: 'M12 5v14M6 13l6 6 6-6',
    edit: 'M5 19l1-4L16 5l3 3L9 18z',
  }
  export type IconName = keyof typeof paths
</script>

<script lang="ts">
  let { name, size = 16 }: { name: IconName; size?: number } = $props()
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7"
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={paths[name]} /></svg>