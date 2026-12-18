// Textos do módulo de GitHub. Cada termo tem a forma simples e a técnica: a simples é a padrão, a técnica
// aparece na dica (tooltip) e toma o lugar da simples no modo avançado.

import type { Conflicts, ProjectState } from './types'

export const mode = $state({ advanced: false })

const words = {
  project: ['Projeto', 'Repositório'],
  clone: ['Baixar projeto', 'Clone'],
  save: ['Salvar versão', 'Commit'],
  title: ['Descreva o que você mudou', 'Mensagem do commit'],
  send: ['Enviar para o GitHub', 'Push'],
  check: ['Buscar novidades', 'Fetch'],
  update: ['Atualizar', 'Pull'],
  line: ['Linha de trabalho', 'Branch'],
  newLine: ['Nova linha de trabalho', 'Nova branch'],
  join: ['Juntar linhas de trabalho', 'Merge'],
  keep: ['Guardar para depois', 'Stash'],
  changes: ['Alterações', 'Working tree'],
  history: ['Histórico', 'Log'],
  review: ['Revisão', 'Pull Requests'],
  newReview: ['Pedir revisão', 'Criar Pull Request'],
  undo: ['Desfazer última versão', 'Reset do último commit'],
  discard: ['Descartar alterações', 'Discard'],
  goBack: ['Voltar a esta versão', 'Restaurar este commit'],
  fork: ['Fazer uma cópia para mim', 'Fork'],
  publish: ['Publicar no GitHub', 'Publicar repositório'],
  conflicts: ['Mudanças que se chocam', 'Conflitos'],
} as const
export type Word = keyof typeof words

/** O termo no modo atual. */
export const w = (k: Word) => words[k][mode.advanced ? 1 : 0]
/** O outro termo, para a dica. */
export const tip = (k: Word) => words[k][mode.advanced ? 0 : 1]

export const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`

// --- erros ---

/** O que o botão do aviso faz; a execução fica em github.svelte.ts. */
export type Fix = 'retry' | 'login' | 'update' | 'conflicts' | 'account' | 'identity' | 'install' | 'sso' | 'setup' | 'keep' | 'publish'
interface Problem {
  title: string
  text: string
  fix?: Fix
  label?: string
}

const problems: Record<string, Problem> = {
  SESSION: { title: 'Sua sessão expirou', text: 'O GitHub pede que você entre de novo de tempos em tempos. Nada do seu trabalho foi perdido.', fix: 'login', label: 'Entrar de novo' },
  AUTH: { title: 'O GitHub não reconheceu a conta', text: 'Este projeto precisa de uma conta que tenha acesso a ele.', fix: 'account', label: 'Escolher a conta' },
  CHOOSE_ACCOUNT: { title: 'Com qual conta?', text: 'Escolha a conta do GitHub que você usa neste projeto.', fix: 'account', label: 'Escolher a conta' },
  NO_ACCOUNT: { title: 'Conta não encontrada', text: 'Esta conta não está mais conectada.', fix: 'login', label: 'Conectar conta' },
  NO_CLIENT_ID: { title: 'Falta uma configuração', text: 'O EditorProMax ainda não foi registrado no GitHub. É feito uma vez só.', fix: 'setup', label: 'Configurar' },
  BAD_CLIENT_ID: { title: 'O GitHub não reconheceu o Client ID', text: 'Confira se ele foi copiado por inteiro da página do app no GitHub.', fix: 'setup', label: 'Corrigir' },
  DEVICE_FLOW_OFF: { title: 'Falta ligar o "Device Flow"', text: 'Na página do app no GitHub, marque "Enable Device Flow" e salve. Depois tente de novo.', fix: 'retry' },
  CODE_EXPIRED: { title: 'O código venceu', text: 'Ele vale por 15 minutos. Peça um novo.', fix: 'retry', label: 'Pedir outro código' },
  DENIED: { title: 'Acesso não autorizado', text: 'O pedido foi recusado na página do GitHub. Se não era a intenção, tente de novo.', fix: 'retry' },
  LOGIN: { title: 'Não foi possível entrar', text: 'O GitHub recusou o pedido de login.', fix: 'retry' },
  SSO: { title: 'A organização pede uma confirmação', text: 'Este projeto é de uma organização com login próprio (SSO). Abra a página dela, confirme o acesso do EditorProMax e tente de novo.', fix: 'sso', label: 'Abrir a página' },
  ORG_BLOCK: { title: 'A organização ainda não liberou este app', text: 'Um administrador dela precisa aprovar o EditorProMax nas configurações da organização no GitHub.' },
  FORBIDDEN: { title: 'Sua conta não pode fazer isso aqui', text: 'A conta usada neste projeto não tem permissão. Peça acesso a quem cuida dele ou use outra conta.', fix: 'account', label: 'Usar outra conta' },
  NOT_FOUND: { title: 'Projeto não encontrado', text: 'Ele pode ter mudado de nome, sido apagado, ou a conta escolhida não tem acesso a ele.' },
  OFFLINE: { title: 'Sem conexão com o GitHub', text: 'Confira sua internet. Seu trabalho continua salvo no computador.', fix: 'retry' },
  GITHUB_DOWN: { title: 'O GitHub está com problemas', text: 'Não é nada com o seu projeto. Espere alguns minutos.', fix: 'retry' },
  RATE: { title: 'Pedidos demais em pouco tempo', text: 'O GitHub pediu uma pausa. Tente de novo daqui a alguns minutos.' },
  GITHUB: { title: 'O GitHub recusou o pedido', text: 'Veja os detalhes para saber o motivo.' },
  REJECTED: { title: 'Há novidades no GitHub', text: 'Alguém enviou versões depois da sua última atualização. Atualize para juntar as duas partes; nada será perdido.', fix: 'update', label: 'Atualizar e tentar de novo' },
  PROTECTED: { title: 'Esta linha de trabalho é protegida', text: 'O projeto não aceita envios diretos para ela. Crie uma nova linha de trabalho e peça uma revisão.' },
  WORKFLOW: { title: 'Falta uma permissão', text: 'Você mudou uma automação do GitHub (pasta .github/workflows). Entre de novo para autorizar esse tipo de envio.', fix: 'login', label: 'Entrar de novo' },
  SECRET: { title: 'Envio bloqueado: há uma senha nos arquivos', text: 'O GitHub encontrou uma senha ou chave numa das versões. Tire-a do arquivo, desfaça a última versão, salve de novo e envie. Se ela já foi usada, troque-a.' },
  BIG_FILE: { title: 'Um arquivo é grande demais', text: 'O GitHub aceita arquivos de até 100 MB. Desfaça a última versão e salve de novo sem esse arquivo.' },
  CONFLICT: { title: 'Há mudanças que se chocam', text: 'As mesmas partes foram alteradas dos dois lados. Escolha, arquivo por arquivo, o que deve ficar.', fix: 'conflicts', label: 'Resolver agora' },
  OVERWRITE: { title: 'Há alterações não salvas no caminho', text: 'Continuar apagaria parte do que você mudou. Guarde as alterações para depois, ou salve uma versão antes.', fix: 'keep', label: 'Guardar e continuar' },
  DIRTY: { title: 'Salve ou guarde suas alterações antes', text: 'Para voltar no tempo com segurança, o projeto não pode ter alterações soltas.', fix: 'keep', label: 'Guardar e continuar' },
  MARKERS: { title: 'O arquivo ainda tem marcas de conflito', text: 'Apague as linhas que começam com <<<<<<<, ======= e >>>>>>> e deixe só o texto final. Depois salve e marque como resolvido.' },
  NO_GIT: { title: 'Falta instalar o Git', text: 'É o programa gratuito que guarda as versões do seu projeto. A instalação leva um ou dois minutos.', fix: 'install', label: 'Instalar o Git' },
  INSTALL: { title: 'A instalação não terminou', text: 'Baixe o instalador em git-scm.com, avance com as opções padrão e volte aqui.', fix: 'retry' },
  IDENTITY: { title: 'Falta seu nome e e-mail', text: 'Cada versão salva registra quem a fez. Escolha a conta deste projeto, ou confira o nome e o e-mail dela.', fix: 'identity', label: 'Conferir' },
  BUSY: { title: 'O projeto está ocupado', text: 'Outro programa, talvez um agente, está usando o controle de versões agora. Espere um instante.', fix: 'retry' },
  OWNERSHIP: { title: 'Esta pasta pertence a outro usuário do Windows', text: 'O Git não mexe em pastas de outro dono, por segurança. Copie o projeto para uma pasta sua.' },
  UNRELATED: { title: 'São dois projetos diferentes', text: 'O que está no computador e o que está no GitHub não têm nada em comum. Baixe o do GitHub em outra pasta.' },
  LONG_PATH: { title: 'Nome de arquivo longo demais', text: 'Use uma pasta com caminho mais curto, como C:\\Projetos.' },
  DISK: { title: 'O disco está cheio', text: 'Libere espaço e tente de novo.', fix: 'retry' },
  FOLDER: { title: 'Não dá para usar esta pasta', text: 'Escolha outra pasta, em que você possa gravar.' },
  FOLDER_EXISTS: { title: 'Já existe uma pasta com esse nome', text: 'Para não misturar arquivos, escolha outro destino ou abra a pasta que já existe.' },
  BAD_LINK: { title: 'Não parece um link de projeto do GitHub', text: 'Ele deve ser assim: https://github.com/dono/projeto' },
  BAD_NAME: { title: 'Nome inválido', text: 'Use letras, números e traços.' },
  EXISTS: { title: 'Já existe um projeto com esse nome', text: 'Você já tem um projeto com esse nome no GitHub. Escolha outro.' },
  HAS_REMOTE: { title: 'Este projeto já está publicado', text: 'Ele já tem um endereço. Use "Enviar para o GitHub".' },
  NOT_PUBLISHED: { title: 'Este projeto ainda não está no GitHub', text: 'Publique-o primeiro.', fix: 'publish', label: 'Publicar no GitHub' },
  NO_TITLE: { title: 'Falta descrever o que mudou', text: 'Uma frase curta já basta, por exemplo: "corrige o botão de login".' },
  NOTHING: { title: 'Não há nada para salvar', text: 'Marque pelo menos um arquivo alterado.' },
  NO_VERSIONS: { title: 'Ainda não há nenhuma versão', text: 'Salve a primeira versão do projeto antes.' },
  NO_LINE: { title: 'Você está numa versão antiga', text: 'Escolha uma linha de trabalho para continuar.' },
  NO_BRANCH: { title: 'Essa linha de trabalho não existe', text: 'Confira o nome, ou deixe em branco para usar a principal.' },
  LINE_EXISTS: { title: 'Já existe uma linha com esse nome', text: 'Escolha outro nome.' },
  NOT_MERGED: { title: 'Há versões só nesta linha', text: 'Elas ainda não foram juntadas a nenhuma outra.' },
  ALREADY_SENT: { title: 'Esta versão já foi enviada', text: 'Outras pessoas podem já ter recebido. Para voltar atrás, use "Voltar a esta versão" no histórico: o passado fica registrado.' },
  SAME_VERSION: { title: 'O projeto já está igual a essa versão', text: 'Não há nada para mudar.' },
  PR_EXISTS: { title: 'Já existe um pedido para esta linha', text: 'As próximas versões que você enviar entram nele sozinhas.' },
  PR_EMPTY: { title: 'Não há nada para revisar', text: 'Esta linha de trabalho não tem versões a mais que a principal.' },
  PR_SAME: { title: 'Você está na linha principal', text: 'Crie uma nova linha de trabalho com suas mudanças e peça a revisão a partir dela.' },
  BINARY: { title: 'Não dá para mostrar este arquivo', text: 'Ele não é de texto nem imagem. A alteração será salva normalmente.' },
  BIG_DIFF: { title: 'Arquivo grande demais para comparar', text: 'A alteração será salva normalmente.' },
  GIT: { title: 'Não deu certo', text: 'O Git recusou a operação. Nada foi perdido. Veja os detalhes para saber o motivo.', fix: 'retry' },
}

export interface Explained extends Problem {
  code: string
  detail: string
}
/** Traduz `@CODIGO|detalhe` do backend; outros erros já vêm escritos para o usuário. */
export function explain(err: unknown): Explained | null {
  const m = /^@([A-Z_]+)\|([\s\S]*)$/.exec(String(err instanceof Error ? err.message : err))
  if (!m) return null
  return { ...(problems[m[1]] ?? problems.GIT), code: m[1], detail: m[2] }
}
export function plain(err: unknown): string {
  const e = explain(err)
  return e ? `${e.title}. ${e.text}` : String(err instanceof Error ? err.message : err)
}

// --- situação ---

export type Action = 'version' | 'start' | 'publish' | 'conflicts' | 'save' | 'update' | 'send' | 'check'
export interface Situation {
  text: string
  action: Action
  label: string
  /** Há algo a fazer: o botão fica em destaque. */
  due: boolean
}

/** O que dizer sobre o projeto e qual é o próximo passo. Um só. */
export function situation(g: ProjectState): Situation {
  if (!g.isRepo) return { text: 'Este projeto ainda não guarda versões', action: 'start', label: 'Começar', due: false }
  if (g.operation || g.changes.some((c) => c.kind === 'conflict')) {
    return { text: 'Há mudanças que se chocam', action: 'conflicts', label: 'Resolver', due: true }
  }
  const parts: string[] = []
  if (g.changes.length) parts.push(`${plural(g.changes.length, 'alteração', 'alterações')} para salvar`)
  if (g.toReceive) parts.push('há novidades no GitHub')
  if (g.toSend && g.hasRemote) parts.push(`${plural(g.toSend, 'versão', 'versões')} para enviar`)
  const joined = parts.join(', ')
  const text = joined ? joined[0].toUpperCase() + joined.slice(1) : ''
  if (g.changes.length) return { text, action: 'save', label: w('save'), due: true }
  if (g.toReceive) return { text, action: 'update', label: w('update'), due: true }
  if (!g.hasRemote) return { text: 'Salvo só neste computador', action: 'publish', label: w('publish'), due: g.hasVersions }
  if (g.toSend || !g.published) {
    return { text: text || 'Esta linha ainda não está no GitHub', action: 'send', label: g.toSend ? `${w('send')} (${g.toSend})` : w('send'), due: true }
  }
  return { text: 'Tudo em dia', action: 'check', label: w('check'), due: false }
}

// --- conflitos ---

export function sides(c: Conflicts) {
  if (c.source === 'github') return { mine: 'Sua versão', other: 'Versão do GitHub', takeOther: 'Ficar com a do GitHub' }
  if (c.source === 'line') return { mine: 'Sua versão', other: `Versão de ${c.name}`, takeOther: `Ficar com a de ${c.name}` }
  if (c.source === 'kept') return { mine: 'Suas alterações', other: 'Versão atual do projeto', takeOther: 'Ficar com a do projeto' }
  return { mine: 'Sua versão', other: 'Outra versão', takeOther: 'Ficar com a outra' }
}

export const kinds: Record<string, { label: string; letter: string }> = {
  new: { label: 'Novo', letter: 'N' },
  modified: { label: 'Modificado', letter: 'M' },
  removed: { label: 'Removido', letter: 'R' },
  renamed: { label: 'Renomeado', letter: '→' },
  conflict: { label: 'Mudanças que se chocam', letter: '!' },
}

export const pullStates: Record<string, string> = {
  open: 'Aguardando revisão', draft: 'Rascunho', merged: 'Aceito', closed: 'Encerrado',
}

export function ago(ms: number): string {
  const min = Math.round((Date.now() - ms) / 60000)
  if (min < 1) return 'agora'
  if (min < 60) return `há ${min} min`
  if (min < 60 * 24) return `há ${Math.round(min / 60)} h`
  const days = Math.round(min / 60 / 24)
  return days < 30 ? `há ${plural(days, 'dia', 'dias')}` : new Date(ms).toLocaleDateString('pt-BR')
}
