import { plain } from './text.svelte'

// Diálogos, menus e avisos: um de cada por vez, desenhados por src/ui/Overlays.svelte.

export interface Choice<T = string> {
  label: string
  value: T
  kind?: 'primary' | 'danger'
}

export interface Dialog {
  title: string
  text?: string
  detail?: string
  /** Detalhe técnico, recolhido em "Ver detalhes". */
  more?: string
  cancel?: string
  input?: { value: string; placeholder?: string }
  choices: Choice[]
  resolve: (r: { value: string | null; input: string }) => void
}

export interface MenuItem {
  label?: string
  hint?: string
  color?: string
  checked?: boolean
  danger?: boolean
  separator?: boolean
  run?: () => void
}

export const ui = $state({
  dialogs: [] as Dialog[],
  menu: null as null | { x: number; y: number; items: MenuItem[] },
  toasts: [] as { id: number; text: string; bad: boolean }[],
  /** Agente cuja janela de configuração está aberta. */
  agentDialog: null as string | null,
})

export function ask(d: Omit<Dialog, 'resolve'>): Promise<string | null> {
  return new Promise((done) => ui.dialogs.push({ ...d, resolve: (r) => done(r.value) }))
}

export async function confirm(title: string, text: string, label: string, danger = false) {
  return (await ask({ title, text, choices: [{ label, value: 'ok', kind: danger ? 'danger' : 'primary' }] })) === 'ok'
}

export function prompt(title: string, value = '', placeholder = '', label = 'OK'): Promise<string | null> {
  return new Promise((done) =>
    ui.dialogs.push({
      title,
      input: { value, placeholder },
      choices: [{ label, value: 'ok', kind: 'primary' }],
      resolve: (r) => done(r.value && r.input.trim() ? r.input.trim() : null),
    }),
  )
}

export function openMenu(e: MouseEvent, items: MenuItem[]) {
  e.preventDefault()
  e.stopPropagation()
  // Aberto por botão: alinha embaixo dele. Pelo botão direito: no cursor.
  const el = e.type === 'contextmenu' ? null : (e.currentTarget as HTMLElement | null)
  const r = el?.getBoundingClientRect()
  ui.menu = { x: r ? r.left : e.clientX, y: r ? r.bottom + 2 : e.clientY, items }
}

let seq = 0
export function toast(text: string, bad = false) {
  const id = ++seq
  ui.toasts.push({ id, text, bad })
  setTimeout(() => dismiss(id), bad ? 9000 : 3500)
}
export function dismiss(id: number) {
  ui.toasts = ui.toasts.filter((t) => t.id !== id)
}

/** Executa e mostra a falha ao usuário; devolve undefined se falhou. */
export async function attempt<T>(p: Promise<T>): Promise<T | undefined> {
  try {
    return await p
  } catch (err) {
    toast(plain(err), true)
  }
}
