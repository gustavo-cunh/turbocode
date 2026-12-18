const KEY = 'mgk-theme'

function readInitial(): boolean {
  try {
    return localStorage.getItem(KEY) !== 'light'
  } catch {
    return true
  }
}

function apply(dark: boolean) {
  const r = document.documentElement
  r.classList.toggle('dark', dark)
  r.style.colorScheme = dark ? 'dark' : 'light'
}

class ThemeStore {
  dark = $state(readInitial())

  constructor() {
    apply(this.dark)
  }

  toggle() {
    this.set(!this.dark)
  }

  set(dark: boolean) {
    this.dark = dark
    apply(dark)
    try {
      localStorage.setItem(KEY, dark ? 'dark' : 'light')
    } catch {
      // ignore storage errors
    }
  }
}

export const theme = new ThemeStore()
