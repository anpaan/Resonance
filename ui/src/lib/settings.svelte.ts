// All app settings, saved on every change. The only place that calls `settingsSet`, because it
// always replaces all of them.
import { settingsGet, settingsSet, type AppSettings, type VisualizerSettings } from './api'

declare global {
  interface Window {
    /** Set by `src-tauri/src/app_settings.rs` before the page is read. */
    __RESONANCE_SETTINGS__?: AppSettings
  }
}

const DEFAULTS: AppSettings = {
  theme: 'dark',
  accent: 'cover',
  visualizer: { bands: 64, range: 90, decay: 40, peak_hold: true },
}

let current = $state.raw<AppSettings>(window.__RESONANCE_SETTINGS__ ?? DEFAULTS)
/** The last save failed. */
let unsaved = $state(false)
let changed = false
let saving = false
let saveAgain = false

export const settings = {
  get current(): AppSettings {
    return current
  },
  /** The current settings will be lost when the app closes. */
  get unsaved(): boolean {
    return unsaved
  },
}

/**
 * After a reload of the page, the start values can be older than the settings in use. Takes those,
 * unless something was changed since.
 */
export async function followReload(): Promise<void> {
  try {
    const saved = await settingsGet()
    if (!changed) current = saved
  } catch (error) {
    console.warn('no settings:', error)
  }
}

export function changeSettings(change: Partial<AppSettings>): void {
  current = { ...current, ...change }
  changed = true
  void save()
}

export function changeVisualizer(change: Partial<VisualizerSettings>): void {
  changeSettings({ visualizer: { ...current.visualizer, ...change } })
}

/** One save at a time, always with the latest settings. */
async function save(): Promise<void> {
  saveAgain = true
  if (saving) return
  saving = true
  while (saveAgain) {
    saveAgain = false
    try {
      await settingsSet(current)
      unsaved = false
    } catch {
      // The reason is in the log.
      unsaved = true
    }
  }
  saving = false
}
