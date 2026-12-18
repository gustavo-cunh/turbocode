// Carregado só quando o primeiro arquivo é aberto. Inclui o editor e o realce de todas as
// linguagens; deixa de fora os serviços de linguagem (o de TypeScript sozinho pesa vários MB).
import 'monaco-editor/features/register.all.js'
import 'monaco-editor/basic-languages/monaco.contribution.js'
import * as monaco from 'monaco-editor/editor/editor.api.js'
import EditorWorker from 'monaco-editor/editor/editor.worker.js?worker'

self.MonacoEnvironment = { getWorker: () => new EditorWorker() }

monaco.editor.defineTheme('mgk-dark', {
  base: 'vs-dark',
  inherit: true,
  rules: [],
  colors: {
    'editor.background': '#060608',
    'editor.foreground': '#ededf0',
    'editor.lineHighlightBackground': '#0c0c10',
    'editor.lineHighlightBorder': '#17171d',
    'editorLineNumber.foreground': '#63636e',
    'editorLineNumber.activeForeground': '#ededf0',
    'editorCursor.foreground': '#e11d2e',
    'editor.selectionBackground': '#e11d2e44',
    'editor.inactiveSelectionBackground': '#e11d2e24',
    'editorWidget.background': '#0c0c10',
    'editorWidget.border': '#ffffff1f',
    'editorSuggestWidget.background': '#0c0c10',
    'editorSuggestWidget.border': '#ffffff1f',
    'editorSuggestWidget.selectedBackground': '#2a0609',
    'input.background': '#111116',
    'input.border': '#ffffff1f',
    'scrollbarSlider.background': '#ffffff1a',
    'scrollbarSlider.hoverBackground': '#ffffff33',
    'scrollbarSlider.activeBackground': '#e11d2e66',
    focusBorder: '#e11d2e',
  },
})

monaco.editor.defineTheme('mgk-light', {
  base: 'vs',
  inherit: true,
  rules: [],
  colors: {
    'editor.background': '#f6f6f7',
    'editor.foreground': '#0e0e12',
    'editor.lineHighlightBackground': '#f1f1f3',
    'editor.lineHighlightBorder': '#e7e7ec',
    'editorLineNumber.foreground': '#6e6e78',
    'editorLineNumber.activeForeground': '#0e0e12',
    'editorCursor.foreground': '#c8102e',
    'editor.selectionBackground': '#c8102e2e',
    'editor.inactiveSelectionBackground': '#c8102e18',
    'editorWidget.background': '#ffffff',
    'editorWidget.border': '#09090b28',
    'editorSuggestWidget.background': '#ffffff',
    'editorSuggestWidget.border': '#09090b28',
    'editorSuggestWidget.selectedBackground': '#fdecef',
    'input.background': '#f1f1f3',
    'input.border': '#09090b28',
    focusBorder: '#c8102e',
  },
})

export const monacoTheme = (dark: boolean) => (dark ? 'mgk-dark' : 'mgk-light')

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
