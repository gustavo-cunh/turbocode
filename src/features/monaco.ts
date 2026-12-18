// Carregado só quando o primeiro arquivo é aberto. Inclui o editor e o realce de todas as
// linguagens; deixa de fora os serviços de linguagem (o de TypeScript sozinho pesa vários MB).
import 'monaco-editor/features/register.all.js'
import 'monaco-editor/basic-languages/monaco.contribution.js'
import * as monaco from 'monaco-editor/editor/editor.api.js'
import EditorWorker from 'monaco-editor/editor/editor.worker.js?worker'

self.MonacoEnvironment = { getWorker: () => new EditorWorker() }

monaco.editor.defineTheme('epm', {
  base: 'vs-dark',
  inherit: true,
  rules: [],
  colors: {
    'editor.background': '#16181b',
    'editor.lineHighlightBackground': '#1c2024',
    'editorLineNumber.foreground': '#59616a',
    'editorWidget.background': '#23272c',
    focusBorder: '#6fb3a8',
  },
})

export function language(path: string): string {
  const name = path.split('/').pop()!.toLowerCase()
  const hit = monaco.languages
    .getLanguages()
    .find(
      (l) =>
        l.filenames?.some((f) => f.toLowerCase() === name) ||
        l.extensions?.some((x) => name.endsWith(x.toLowerCase())),
    )
  if (hit) return hit.id
  if (/\.(json|jsonc)$/.test(name)) return 'javascript'
  if (/\.(svelte|vue|astro)$/.test(name)) return 'html'
  if (/\.toml$/.test(name)) return 'ini'
  return 'plaintext'
}

export { monaco }
