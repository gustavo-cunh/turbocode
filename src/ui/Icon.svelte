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
    back: 'M15 6l-6 6 6 6',
    code: 'M8 7l-5 5 5 5M16 7l5 5-5 5',
    rotate: 'M4 9h10v11H4zM10 5h6a4 4 0 0 1 4 4v3M17.5 9.5L20 12l2.5-2.5',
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
    person: 'M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM4 20c1-4 4-6 8-6s7 2 8 6',
    lock: 'M6 11h12v9H6zM8 11V8a4 4 0 0 1 8 0v3',
    copy: 'M9 9h11v11H9zM5 15V4h11',
    cloud: 'M7 18a4 4 0 0 1 0-8 5 5 0 0 1 10-1 4 4 0 0 1 0 9z',
    home: 'M4 11l8-7 8 7v9h-5v-6H9v6H4z',
    edit: 'M5 19l1-4L16 5l3 3L9 18z',
    sun: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4',
    moon: 'M20 14.5A8.5 8.5 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z',
    book: 'M4 5.5A2.5 2.5 0 0 1 6.5 3H20v17H6.5A2.5 2.5 0 0 0 4 22V5.5zM8 7h8M8 11h6',
    gauge: 'M12 14l4-4M4 16a8 8 0 1 1 16 0H4z',
    globe: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18',
    server: 'M4 5h16v5H4zM4 14h16v5H4zM8 7.5h.01M8 16.5h.01',
    download: 'M12 4v11M7 11l5 5 5-5M5 20h14',
    brain: 'M9 4a3 3 0 0 0-3 3v1a2.5 2.5 0 0 0 0 5v1a3 3 0 0 0 6 0V7a3 3 0 0 0-3-3zM15 4a3 3 0 0 1 3 3v1a2.5 2.5 0 0 1 0 5v1a3 3 0 0 1-6 0',
    spark: 'M12 3l2.2 5.8L20 11l-5.8 2.2L12 19l-2.2-5.8L4 11l5.8-2.2z',
    wifi: 'M5 12.5a10 10 0 0 1 14 0M8.5 16a5.5 5.5 0 0 1 7 0M12 19.5h.01',
  }
  export type IconName = keyof typeof paths
</script>

<script lang="ts">
  let { name, size = 16 }: { name: IconName; size?: number } = $props()
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"
  stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={paths[name]} /></svg>