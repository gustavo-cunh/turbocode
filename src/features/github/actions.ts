// Ações usadas em mais de um lugar do módulo.
import { tick } from 'svelte'
import type { Project } from '../../stores/app.svelte'
import { gh } from '../../stores/github.svelte'
import { explain, mode, plural, w, type Action } from '../../stores/text.svelte'
import { ask, confirm, prompt, toast, ui, type MenuItem } from '../../stores/ui.svelte'

export async function next(p: Project, action: Action) {
  switch (action) {
    case 'save': {
      p.view = 'git'
      p.gitTab = 'changes'
      await tick()
      return document.getElementById('version-title')?.focus()
    }
    case 'conflicts':
      return p.openConflicts()
    case 'start':
      return start(p)
    case 'publish':
      return void (await gh.publish(p))
    case 'update':
      return void (await p.act('update', () => p.fs.gh.update(false), 'Projeto atualizado.'))
    case 'send':
      return void (await p.act('send', () => p.fs.gh.send(), 'Enviado para o GitHub.'))
    case 'check': {
      await p.act('check', () => p.fs.gh.fetch())
      if (p.git && !p.git.toReceive) toast('Nenhuma novidade no GitHub.')
    }
  }
}

async function start(p: Project) {
  const r = await ask({
    title: 'Guardar versões deste projeto?',
    text: 'Você passa a poder salvar versões, ver o que mudou e voltar atrás. Pode ficar só no seu computador ou ir também para o GitHub.',
    choices: [
      { label: 'Só neste computador', value: 'local' },
      { label: w('publish'), value: 'publish', kind: 'primary' },
    ],
  })
  if (r === 'local') await p.act('start', () => p.fs.git.init(), 'Pronto. Salve a primeira versão quando quiser.')
  if (r === 'publish') await gh.publish(p)
}

/** Com alterações soltas, pergunta o que fazer com elas. Vazio = desistiu. */
async function aside(p: Project): Promise<boolean | null> {
  if (!p.git?.changes.length) return false
  const r = await ask({
    title: `Você tem ${plural(p.git.changes.length, 'alteração não salva', 'alterações não salvas')}`,
    text: 'O que fazer com isso ao trocar de linha de trabalho?',
    choices: [
      { label: 'Levar comigo', value: 'bring' },
      { label: w('keep'), value: 'keep', kind: 'primary' },
    ],
  })
  return r === null ? null : r === 'keep'
}

export async function newLine(p: Project) {
  const name = await prompt(w('newLine'), '', 'Por exemplo: tela de login', 'Criar')
  if (!name) return
  const keep = await aside(p)
  if (keep === null) return
  const made = await p.act('line', () => p.fs.lines.change(name, true, keep))
  if (made) toast(`Você está em "${made}". O que você salvar aqui não mexe nas outras linhas.`)
}

async function goTo(p: Project, name: string) {
  const keep = await aside(p)
  if (keep === null) return
  await p.act('line', () => p.fs.lines.change(name, false, keep), `Você está em "${name}".`)
}

async function removeLine(p: Project, name: string) {
  const ok = await confirm(`Apagar "${name}" deste computador?`, 'A linha de trabalho que estiver no GitHub não muda.', 'Apagar', true)
  if (!ok) return
  try {
    await p.fs.lines.remove(name, false)
  } catch (err) {
    const e = explain(err)
    if (e?.code !== 'NOT_MERGED') return void (await p.act('line', () => p.fs.lines.remove(name, false)))
    const sure = await confirm(`"${name}" tem versões que não estão em nenhum outro lugar`, 'Se você apagar, elas serão perdidas de vez.', 'Apagar mesmo assim', true)
    if (!sure) return
    await p.act('line', () => p.fs.lines.remove(name, true))
  }
  toast(`"${name}" foi apagada.`)
}

export async function lineMenu(e: MouseEvent, p: Project) {
  const at = (e.currentTarget as HTMLElement).getBoundingClientRect()
  const l = await gh.run(() => p.fs.lines.list(), p)
  if (!l) return
  const items: MenuItem[] = [
    { label: `${w('newLine')}…`, run: () => void newLine(p) },
    { label: `${w('join')}…`, run: () => void gh.join(p) },
    { separator: true },
    ...l.local.map((name) => ({ label: name, checked: name === l.current, run: () => void (name !== l.current && goTo(p, name)) })),
  ]
  if (l.remote.length) {
    items.push({ separator: true }, ...l.remote.map((name) => ({ label: name, hint: 'no GitHub', run: () => void goTo(p, name) })))
  }
  const others = l.local.filter((n) => n !== l.current)
  if (mode.advanced && others.length) {
    items.push({ separator: true }, ...others.map((n) => ({ label: `Apagar ${n}…`, danger: true, run: () => void removeLine(p, n) })))
  }
  ui.menu = { x: at.left, y: at.bottom + 2, items }
}
