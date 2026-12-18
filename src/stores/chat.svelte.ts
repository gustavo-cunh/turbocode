// Uma conversa na tela. O backend guarda tudo; aqui fica só a cópia que está sendo desenhada.
import { api } from './api'
import type { ChatItem, ChatMeta, ChatPatch, Choice } from './types'

/** Conversas visíveis agora. Eventos das outras podem ser ignorados: ao abrir, o estado vem inteiro. */
export const openChats = new Map<string, Chat>()

/** Rascunhos sobrevivem à troca de painel e de aba. */
export const drafts: Record<string, string> = {}

export class Chat {
  id: string
  items = $state<ChatItem[]>([])
  meta = $state<ChatMeta>({
    ready: false, busy: false, approvals: [], queued: [], options: [], usage: { used: 0, size: 0 },
  })
  commands = $state.raw<Choice[]>([])
  loaded = $state(false)
  private rev = 0
  private waiting: [number, ChatPatch][] = []
  private timer = 0

  constructor(id: string) {
    this.id = id
  }

  async open() {
    openChats.set(this.id, this)
    const s = await api.chat.state(this.id)
    this.items = s.items
    this.meta = s.meta
    this.commands = s.commands
    this.rev = s.rev
    this.loaded = true
    this.flush()
  }

  close() {
    clearTimeout(this.timer)
    if (openChats.get(this.id) === this) openChats.delete(this.id)
  }

  /** O texto chega em pedacinhos; aplicar em lotes evita redesenhar a cada palavra. */
  push(rev: number, patch: ChatPatch) {
    this.waiting.push([rev, patch])
    if (this.loaded && !this.timer) this.timer = window.setTimeout(() => this.flush(), 40)
  }

  private flush() {
    this.timer = 0
    for (const [rev, patch] of this.waiting) {
      if (rev <= this.rev) continue
      this.rev = rev
      this.apply(patch)
    }
    this.waiting = []
  }

  private apply(p: ChatPatch) {
    if (p.op === 'meta') this.meta = p.meta
    else if (p.op === 'commands') this.commands = p.commands
    else if (p.op === 'append') {
      const item = this.items.findLast((i) => i.id === p.itemId)
      if (item) item.text += p.text
    } else {
      const i = this.items.findLastIndex((x) => x.id === p.item.id)
      if (i >= 0) this.items[i] = p.item
      else this.items.push(p.item)
    }
  }
}
