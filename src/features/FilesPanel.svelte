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
    <button class="item" class:sel={p.active === f.path} style:padding-left="{10 + depth * 14}px"
      aria-expanded={f.isDir ? open : undefined} onclick={() => toggle(f)} oncontextmenu={(e) => menu(e, f)}>
      <span class="chev" class:open>{#if f.isDir}<Icon name="chevron" size={12} />{/if}</span>
      <span class="ell" class:dir={f.isDir}>{f.name}</span>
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
  .chev { width: 14px; flex: none; display: grid; place-items: center; color: var(--muted); }
  .chev.open { transform: rotate(90deg); }
  .dir { color: #c3cad1; }
</style>
