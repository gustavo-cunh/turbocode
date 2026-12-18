const KEY = 'tc-editor-settings'

export interface EditorSettings {
  fontSize: number
  tabSize: number
  wordWrap: 'off' | 'on'
  minimap: boolean
  autoSave: boolean
  lineNumbers: 'on' | 'relative'
  fontLigatures: boolean
}

const DEFAULTS: EditorSettings = {
  fontSize: 13,
  tabSize: 2,
  wordWrap: 'off',
  minimap: false,
  autoSave: true,
  lineNumbers: 'on',
  fontLigatures: true,
}

function load(): EditorSettings {
  try {
    return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(KEY) ?? '{}') }
  } catch {
    return { ...DEFAULTS }
  }
}

class SettingsStore {
  private initial = load()
  fontSize = $state(this.initial.fontSize)
  tabSize = $state(this.initial.tabSize)
  wordWrap = $state<'off' | 'on'>(this.initial.wordWrap)
  minimap = $state(this.initial.minimap)
  autoSave = $state(this.initial.autoSave)
  lineNumbers = $state<'on' | 'relative'>(this.initial.lineNumbers)
  fontLigatures = $state(this.initial.fontLigatures)

  /** Estado ao vivo do cursor no editor ativo, para a barra de status. */
  cursor = $state<{ line: number; col: number; lang: string }>({ line: 1, col: 1, lang: '' })

  save() {
    try {
      const data: EditorSettings = {
        fontSize: this.fontSize,
        tabSize: this.tabSize,
        wordWrap: this.wordWrap,
        minimap: this.minimap,
        autoSave: this.autoSave,
        lineNumbers: this.lineNumbers,
        fontLigatures: this.fontLigatures,
      }
      localStorage.setItem(KEY, JSON.stringify(data))
    } catch {
      // ignore
    }
  }

  update<K extends keyof EditorSettings>(k: K, v: EditorSettings[K]) {
    ;(this as Record<string, unknown>)[k] = v
    this.save()
  }
}

export const settings = new SettingsStore()
