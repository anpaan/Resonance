// Shows the theme and accent colour of the settings.
import { getCurrentWindow } from '@tauri-apps/api/window'
import { coverAccent, type Accent, type AppSettings } from './api'
import { changeSettings, followReload, settings } from './settings.svelte'

export type Theme = AppSettings['theme']
export type AccentChoice = AppSettings['accent']
export type FixedAccent = Exclude<AccentChoice, 'cover'>

export const fixedAccents = {
  teal: { dark: '#86cdbd', light: '#1f6f61' },
  amber: { dark: '#e9b872', light: '#7e5402' },
  blue: { dark: '#9db2f2', light: '#495a93' },
  rose: { dark: '#e79aae', light: '#894559' },
} satisfies Record<FixedAccent, Accent>

/** The cover whose accent was asked for last. */
let wantedCover: string | null = null
let fromCover: Accent | null = null

/** Call before the UI is mounted, so that it starts in the saved theme and accent. */
export function startTheme(): void {
  const root = document.documentElement
  // The accent must not fade in from the default one.
  root.style.transition = 'none'
  show()
  void getComputedStyle(root).getPropertyValue('--accent')
  root.style.transition = ''
  void followReload().then(show)
}

function show(): void {
  document.documentElement.dataset.theme = settings.current.theme
  applyAccent()
}

export async function setTheme(next: Theme): Promise<void> {
  changeSettings({ theme: next })
  show()
  // There is no title bar, but native menus and the window shadow follow the app theme.
  await getCurrentWindow().setTheme(next)
}

export function setAccent(next: AccentChoice): void {
  changeSettings({ accent: next })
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
  const { theme, accent } = settings.current
  const colours = accent === 'cover' ? (fromCover ?? fixedAccents.teal) : fixedAccents[accent]
  document.documentElement.style.setProperty('--accent', colours[theme])
}
