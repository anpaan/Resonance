// Current theme and accent colour, saved on every change.
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  coverAccent,
  settingsGet,
  settingsSet,
  type Accent,
  type AppSettings,
} from './api'

export type Theme = AppSettings['theme']
export type AccentChoice = AppSettings['accent']
export type FixedAccent = Exclude<AccentChoice, 'cover'>

export const fixedAccents = {
  teal: { dark: '#86cdbd', light: '#1f6f61' },
  amber: { dark: '#e9b872', light: '#7e5402' },
  blue: { dark: '#9db2f2', light: '#495a93' },
  rose: { dark: '#e79aae', light: '#894559' },
} satisfies Record<FixedAccent, Accent>

declare global {
  interface Window {
    /** Set by `src-tauri/src/app_settings.rs` before the page is read. */
    __RESONANCE_SETTINGS__?: AppSettings
  }
}

const start = window.__RESONANCE_SETTINGS__ ?? { theme: 'dark', accent: 'cover' }
let current = $state<Theme>(start.theme)
let accent = $state<AccentChoice>(start.accent)
/** The last save failed. */
let unsaved = $state(false)
let chosen = false
let saving = false
let saveAgain = false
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
  /** The current choice will be lost when the app closes. */
  get unsaved(): boolean {
    return unsaved
  },
}

/** Call before the UI is mounted, so that it starts in the saved theme and accent. */
export function startTheme(): void {
  const root = document.documentElement
  // The accent must not fade in from the default one.
  root.style.transition = 'none'
  show()
  void getComputedStyle(root).getPropertyValue('--accent')
  root.style.transition = ''
  void followReload()
}

/** After a reload of the page, the start values can be older than the settings in use. */
async function followReload(): Promise<void> {
  try {
    const saved = await settingsGet()
    if (chosen) return
    current = saved.theme
    accent = saved.accent
    show()
  } catch (error) {
    console.warn('no settings:', error)
  }
}

function show(): void {
  document.documentElement.dataset.theme = current
  applyAccent()
}

/** One save at a time, always with the latest choice. */
async function save(): Promise<void> {
  chosen = true
  saveAgain = true
  if (saving) return
  saving = true
  while (saveAgain) {
    saveAgain = false
    try {
      await settingsSet({ theme: current, accent })
      unsaved = false
    } catch {
      // The reason is in the log.
      unsaved = true
    }
  }
  saving = false
}

export async function setTheme(next: Theme): Promise<void> {
  current = next
  show()
  void save()
  // There is no title bar, but native menus and the window shadow follow the app theme.
  await getCurrentWindow().setTheme(next)
}

export function setAccent(next: AccentChoice): void {
  accent = next
  applyAccent()
  void save()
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
