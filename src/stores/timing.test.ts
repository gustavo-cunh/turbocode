import assert from 'node:assert/strict'
import { beforeEach, mock, test } from 'node:test'
import { autosaver, poll } from './timing.ts'

const page = { hidden: false, focus: true }
const win = new EventTarget()
Object.assign(globalThis, {
  document: { get hidden() { return page.hidden }, hasFocus: () => page.focus },
  window: win,
})

beforeEach(() => {
  mock.timers.reset()
  mock.timers.enable({ apis: ['setInterval', 'setTimeout'] })
  Object.assign(page, { hidden: false, focus: true })
})

const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve()
}
async function pass(times: number, ms: number) {
  for (let i = 0; i < times; i++) {
    mock.timers.tick(ms)
    await settle()
  }
}

test('consulta no ritmo normal, devagar em segundo plano e nunca minimizada', async () => {
  let n = 0
  const stop = poll(() => n++, 1000)
  await pass(3, 1000)
  assert.equal(n, 3)
  page.focus = false
  await pass(10, 1000)
  assert.equal(n, 5)
  page.hidden = true
  await pass(10, 1000)
  assert.equal(n, 5)
  page.hidden = false
  win.dispatchEvent(new Event('focus'))
  await settle()
  assert.equal(n, 6, 'ao voltar, atualiza na hora')
  stop()
  page.focus = true
  win.dispatchEvent(new Event('focus'))
  await pass(3, 1000)
  assert.equal(n, 6)
})

test('não empilha consultas lentas e continua depois de um erro', async () => {
  let started = 0
  let finish = () => {}
  const stop = poll(() => {
    started++
    return new Promise<void>((_, fail) => (finish = () => fail(new Error('x'))))
  }, 1000)
  await pass(4, 1000)
  assert.equal(started, 1)
  finish()
  await settle()
  await pass(1, 1000)
  assert.equal(started, 2)
  stop()
})

test('sair do arquivo salva o que estava pendente, uma vez só', () => {
  let saved = 0
  const a = autosaver(() => saved++)
  a.flush()
  assert.equal(saved, 0, 'sem edição, nada a salvar')
  a.touch()
  mock.timers.tick(500)
  a.touch()
  mock.timers.tick(500)
  assert.equal(saved, 0, 'ainda digitando')
  a.flush()
  mock.timers.tick(2000)
  assert.equal(saved, 1)
  a.touch()
  mock.timers.tick(900)
  assert.equal(saved, 2)
  a.touch()
  a.cancel()
  mock.timers.tick(2000)
  assert.equal(saved, 2)
})
