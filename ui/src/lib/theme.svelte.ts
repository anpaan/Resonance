// Current theme and accent colour. Not saved yet (T-022).
import { getCurrentWindow } from '@tauri-apps/api/window'
import { coverAccent, type Accent } from './api'

export type Theme = 'dark' | 'light'

export const fixedAccents = {
  teal: { dark: '#86cdbd', light: '#1f6f61' },
  amber: { dark: '#e9b872', light: '#7e5402' },
  blue: { dark: '#9db2f2', light: '#495a93' },
  rose: { dark: '#e79aae', light: '#894559' },
} satisfies Record<string, Accent>

export type FixedAccent = keyof typeof fixedAccents
export type AccentChoice = 'cover' | FixedAccent

let current = $state<Theme>('dark')
let accent = $state<AccentChoice>('cover')
/** The cover whose accent was asked for last. */
let wantedCover: string | null = null
let fromCover: Accent | null = null

export const theme = {
  get current(): Theme {
    return current
  },
  get accent(): AccentChoice {
    return accent
  },
}

export async function setTheme(next: Theme): Promise<void> {
  current = next
  document.documentElement.dataset.theme = next
  applyAccent()
  // There is no title bar, but native menus and the window shadow follow the app theme.
  await getCurrentWindow().setTheme(next)
}

export function setAccent(next: AccentChoice): void {
  accent = next
  applyAccent()
}

/** Takes the accent from this cover. The old accent stays until the new one is known. */
export async function followCover(hash: string | null): Promise<void> {
  wantedCover = hash
  let next: Accent | null = null
  if (hash !== null) {
    try {
      next = await coverAccent(hash)
    } catch (error) {
      if (wantedCover === hash) console.warn('no accent from this cover:', error)
    }
    // Another cover came while waiting; its own call sets the accent.
    if (wantedCover !== hash) return
  }
  fromCover = next
  applyAccent()
}

function applyAccent(): void {
  const colours = accent === 'cover' ? (fromCover ?? fixedAccents.teal) : fixedAccents[accent]
  document.documentElement.style.setProperty('--accent', colours[current])
}
