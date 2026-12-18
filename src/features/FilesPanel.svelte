<script lang="ts">
  import { openPath, revealItemInDir } from '@tauri-apps/plugin-opener'
  import type { Project } from '../stores/app.svelte'
  import type { FileEntry } from '../stores/types'
  import { attempt, confirm, openMenu, prompt, type MenuItem } from '../stores/ui.svelte'
  import Icon from '../ui/Icon.svelte'

  let { p }: { p: Project } = $props()

  $effect(() => {
    const t = setInterval(() => void p.refreshTree(), 4000)
    return () => clearInterval(t)
  })

  const parent = (path: string) => path.split('/').slice(0, -1).join('/')
  const join = (dir: string, name: string) => (dir ? `${dir}/${name}` : name)
  const ok = async (job: Promise<unknown>) => (await attempt(job.then(() => true))) === true

  const DIMMED = new Set(['node_modules', 'dist', 'build', 'target', '.git', '.cargo', '.next', '.svelte-kit', '__pycache__', '.venv'])
  const PRIORITY: Record<string, number> = { conflict: 4, removed: 3, modified: 2, renamed: 2, new: 1 }

  const gitStatus = $derived.by(() => {
    const files = new Map<string, string>()
    const dirs = new Map<string, string>()
    for (const c of p.git?.changes ?? []) {
      const path = c.path.replaceAll('\\', '/')
      files.set(path, c.kind)
      const parts = path.split('/')
      for (let i = 1; i < parts.length; i++) {
        const dir = parts.slice(0, i).join('/')
        const prev = dirs.get(dir)
        if (!prev || (PRIORITY[c.kind] ?? 0) > (PRIORITY[prev] ?? 0)) dirs.set(dir, c.kind)
      }
    }
    return { files, dirs }
  })

  const badgeOf = (kind: string | undefined) => {
    if (kind === 'modified' || kind === 'renamed') return 'M'
    if (kind === 'new') return 'U'
    if (kind === 'removed') return 'D'
    if (kind === 'conflict') return '!'
    return ''
  }
  const titleOf = (kind: string | undefined) => {
    if (kind === 'modified') return 'Modificado'
    if (kind === 'renamed') return 'Renomeado'
    if (kind === 'new') return 'Novo (não rastreado)'
    if (kind === 'removed') return 'Excluído'
    if (kind === 'conflict') return 'Conflito'
    return ''
  }

  async function toggle(f: FileEntry) {
    if (!f.isDir) return p.openFile(f.path)
    if (p.expanded.includes(f.path)) {
      p.expanded = p.expanded.filter((x) => x !== f.path)
    } else {
      p.expanded.push(f.path)
      await p.listDir(f.path)
    }
  }

  async function create(dir: string, isDir: boolean) {
    const name = await prompt(isDir ? 'Nova pasta' : 'Novo arquivo', '', isDir ? 'nome da pasta' : 'nome.ext')
    if (!name) return
    const path = join(dir, name.replaceAll('\\', '/'))
    if (!(await ok(p.fs.create(path, isDir)))) return
    if (dir && !p.expanded.includes(dir)) p.expanded.push(dir)
    await p.refreshTree()
    if (!isDir) await p.openFile(path)
  }

  async function rename(f: FileEntry) {
    const name = await prompt('Renomear', f.name)
    if (!name || name === f.name) return
    const to = join(parent(f.path), name)
    if (!(await ok(p.fs.rename(f.path, to)))) return
    for (const d of p.docs) {
      if (d.kind !== 'file' || (d.path !== f.path && !d.path.startsWith(f.path + '/'))) continue
      const next = to + d.path.slice(f.path.length)
      if (p.active === d.key) p.active = next
      d.path = next
      d.key = next
    }
    await p.refreshTree()
  }

  async function recycle(f: FileEntry) {
    if (!(await confirm(`Excluir ${f.name}?`, 'O item vai para a Lixeira do Windows.', 'Mover para a Lixeira', true))) return
    await ok(p.fs.recycle(f.path))
    await p.refreshTree()
  }

  function menu(e: MouseEvent, f?: FileEntry) {
    const dir = !f ? '' : f.isDir ? f.path : parent(f.path)
    const full = [p.ws.path, ...(f ? f.path.split('/') : [])].join('\\')
    const items: MenuItem[] = [
      { label: 'Novo arquivo…', run: () => create(dir, false) },
      { label: 'Nova pasta…', run: () => create(dir, true) },
      { separator: true },
      { label: 'Copiar caminho', run: () => navigator.clipboard.writeText(full) },
      { label: 'Mostrar no Explorador', run: () => ok(f ? revealItemInDir(full) : openPath(full)) },
    ]
    if (f) {
      items.push(
        { separator: true },
        { label: 'Renomear…', run: () => rename(f) },
        { label: 'Excluir', danger: true, run: () => recycle(f) },
      )
    }
    openMenu(e, items)
  }
</script>

{#snippet level(dir: string, depth: number)}
  {#each p.tree[dir] ?? [] as f (f.path)}
    {@const open = f.isDir && p.expanded.includes(f.path)}
    {@const st = f.isDir ? gitStatus.dirs.get(f.path) : gitStatus.files.get(f.path)}
    {@const dim = !st && DIMMED.has(f.name)}
    <button class="item" class:sel={p.active === f.path} style:padding-left="{10 + depth * 14}px"
      aria-expanded={f.isDir ? open : undefined} title={st ? `${f.path} — ${titleOf(st)}` : f.path}
      onclick={() => toggle(f)} oncontextmenu={(e) => menu(e, f)}>
      <span class="chev" class:open>{#if f.isDir}<Icon name="chevron" size={12} />{/if}</span>
      <span class="ell grow fname" class:dir={f.isDir} class:dim
        class:st-mod={st === 'modified' || st === 'renamed'}
        class:st-new={st === 'new'}
        class:st-bad={st === 'removed' || st === 'conflict'}>{f.name}</span>
      {#if st}
        {#if f.isDir}
          <span class="gdot" class:st-mod={st === 'modified' || st === 'renamed'} class:st-new={st === 'new'} class:st-bad={st === 'removed' || st === 'conflict'} aria-label={titleOf(st)}></span>
        {:else}
          <span class="gbadge tnum" class:st-mod={st === 'modified' || st === 'renamed'} class:st-new={st === 'new'} class:st-bad={st === 'removed' || st === 'conflict'}>{badgeOf(st)}</span>
        {/if}
      {/if}
    </button>
    {#if open}{@render level(f.path, depth + 1)}{/if}
  {/each}
{/snippet}

<div class="panel-head">
  <span class="grow ell" title={p.ws.path}>{p.ws.name}</span>
  <button class="ib" aria-label="Novo arquivo" title="Novo arquivo" onclick={() => create('', false)}><Icon name="plus" size={15} /></button>
  <button class="ib" aria-label="Nova pasta" title="Nova pasta" onclick={() => create('', true)}><Icon name="folder" size={15} /></button>
</div>
<div class="scroll" role="presentation" oncontextmenu={(e) => menu(e)}>
  {@render level('', 0)}
  {#if p.tree['']?.length === 0}<p class="empty">Pasta vazia.</p>{/if}
</div>

<style>
  .chev { width: 14px; flex: none; display: grid; place-items: center; color: var(--text-3); transition: transform 120ms ease; }
  .chev.open { transform: rotate(90deg); }
  .fname { font-size: 13px; }
  .dir { color: var(--text); font-weight: 500; }
  .dim { color: var(--text-3); opacity: 0.72; }
  .st-mod { color: var(--warn); }
  .st-new { color: var(--ok); }
  .st-bad { color: var(--down); }
  .gbadge { flex: none; width: 14px; text-align: center; font-size: 11px; font-weight: 700; }
  .gdot { flex: none; width: 6px; height: 6px; border-radius: 50%; margin-right: 4px; background: currentColor; }
</style>
