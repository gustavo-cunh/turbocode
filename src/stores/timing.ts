// Temporizadores sem dependência da interface, para poderem ser testados sozinhos.

/** Com a janela em segundo plano, uma consulta a cada tantas. */
const SLOW = 5

/**
 * Repete uma consulta enquanto alguém está olhando: a cada `ms` com a janela em foco, mais devagar em
 * segundo plano e nunca com ela minimizada. Ao voltar, consulta na hora. Não começa outra antes de a anterior acabar.
 */
export function poll(job: () => unknown, ms: number): () => void {
  let running = false
  let skipped = 0
  async function run() {
    if (running) return
    running = true
    skipped = 0
    try {
      await job()
    } catch {
      // Quem consulta mostra os próprios erros; a próxima vez tenta de novo.
    } finally {
      running = false
    }
  }
  const timer = setInterval(() => {
    if (document.hidden) return
    if (document.hasFocus() || ++skipped >= SLOW) void run()
  }, ms)
  const back = () => void run()
  window.addEventListener('focus', back)
  return () => {
    clearInterval(timer)
    window.removeEventListener('focus', back)
  }
}

/** Salva pouco depois da última tecla. `flush` salva já o que estiver pendente, ao sair do arquivo. */
export function autosaver(save: () => void, ms = 900) {
  let timer: ReturnType<typeof setTimeout> | undefined
  const cancel = () => {
    clearTimeout(timer)
    timer = undefined
  }
  return {
    touch() {
      cancel()
      timer = setTimeout(() => {
        timer = undefined
        save()
      }, ms)
    },
    flush() {
      if (timer === undefined) return
      cancel()
      save()
    },
    cancel,
  }
}
