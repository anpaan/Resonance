// Typed wrappers over Tauri commands and events. Components call these, never `invoke` directly.
import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

export interface AppInfo {
  name: string
  version: string
}

export function appInfo(): Promise<AppInfo> {
  return invoke<AppInfo>('app_info')
}

/** Mirrors `settings::app::AppSettings`. */
export interface AppSettings {
  theme: 'dark' | 'light'
  /** `cover` takes the colour from the album cover. */
  accent: 'cover' | 'teal' | 'amber' | 'blue' | 'rose'
  visualizer: VisualizerSettings
}

/** Mirrors `settings::app::Visualizer`. */
export interface VisualizerSettings {
  bands: 32 | 64 | 96 | 128
  /** How far down the dB axis goes from 0 dBFS. */
  range: 60 | 75 | 90
  /** How fast bars and peaks fall, in dB per second. */
  decay: 20 | 40 | 80
  peak_hold: boolean
}

export function settingsGet(): Promise<AppSettings> {
  return invoke<AppSettings>('settings_get')
}

/** Saves all settings. Rejects with a text for the user. */
export function settingsSet(settings: AppSettings): Promise<void> {
  return invoke<void>('settings_set', { settings })
}

/** Mirrors `media::MediaSnapshot`, which documents the fields. */
export interface MediaSnapshot {
  app_id: string
  title: string
  artist: string
  album: string
  raw_artist: string
  raw_album: string
  duration_ms: number | null
  position_ms: number
  position_ts: number
  position_moving: boolean
  playing: boolean
  can_prev: boolean
  can_toggle: boolean
  can_next: boolean
  cover_hash: string | null
}

export type MediaAction = 'prev' | 'toggle' | 'next'

/** `null` while there is no media, or while the backend is still starting. */
export function mediaGet(): Promise<MediaSnapshot | null> {
  return invoke<MediaSnapshot | null>('media_get')
}

/** Rejects with a message if the player does not take the command. */
export function mediaControl(action: MediaAction): Promise<void> {
  return invoke<void>('media_control', { action })
}

export function onMediaChanged(
  handler: (snapshot: MediaSnapshot | null) => void,
): Promise<UnlistenFn> {
  return listen<MediaSnapshot | null>('media_changed', (event) => handler(event.payload))
}

/** Mirrors `EqStatus` in `src-tauri/src/eq_setup.rs`. */
export type EqStatus =
  | { state: 'not_installed' }
  | { state: 'no_include'; has_backup: boolean }
  | { state: 'other_content' }
  | { state: 'ready'; active_exists: boolean }

// These three return the current status and reject with a text for the user.

export function eqStatus(): Promise<EqStatus> {
  return invoke<EqStatus>('eq_status')
}

/** Connects to Equalizer APO, or repairs the connection. */
export function eqSetup(): Promise<EqStatus> {
  return invoke<EqStatus>('eq_setup')
}

/** Puts back the config from before the setup. */
export function eqRestore(): Promise<EqStatus> {
  return invoke<EqStatus>('eq_restore')
}

export type EqFilterKind = 'pk' | 'lsc' | 'hsc' | 'lp' | 'hp'

/** Mirrors `eq::Filter`, whose crate has the limits of the values. */
export interface EqFilter {
  enabled: boolean
  kind: EqFilterKind
  /** Hz. */
  fc: number
  /** Ignored for `lp` and `hp`. */
  gain_db: number
  q: number
}

/** Mirrors `eq::EqProfile`. */
export interface EqProfile {
  id: string
  name: string
  /** The manual preamp, used when `auto_preamp` is off. */
  preamp_db: number
  auto_preamp: boolean
  filters: EqFilter[]
}

/** Mirrors `EqProfiles` in `src-tauri/src/eq_profiles.rs`. */
export interface EqProfiles {
  /** Never empty. */
  profiles: EqProfile[]
  /** Id of the selected profile. */
  selected: string
  bypass: boolean
  /** A problem with the saved file, as a text for the user. */
  notice: string | null
  /** Why Equalizer APO does not have the current EQ, as a text for the user. */
  apply_error: string | null
  /** Equalizer APO still uses an older EQ, found at the start of the app. */
  unapplied: boolean
}

// These return the full state, except `eqPreview`. A rejected change has changed nothing.

export function eqProfiles(): Promise<EqProfiles> {
  return invoke<EqProfiles>('eq_profiles')
}

/** Adds an empty profile, or a copy of `from`, as the last one. Does not select it. */
export function eqCreate(name: string, from?: string): Promise<EqProfiles> {
  return invoke<EqProfiles>('eq_create', { name, from })
}

/** An EQ read from an Equalizer APO text. */
export interface EqFound {
  /** `null` if the text has no preamp. */
  preamp_db: number | null
  filters: EqFilter[]
  /** Lines that cannot be used. `line` counts from 1. */
  skipped: { line: number; text: string; reason: string }[]
}

/** What a file has. Mirrors `Picked` in `src-tauri/src/eq_import.rs`. */
export interface EqPicked extends EqFound {
  /** Suggested from the file name. */
  name: string
}

/**
 * Lets the user choose an Equalizer APO text file; `null` if they cancel. Adds nothing. Rejects
 * with a text for the user.
 */
export function eqImportPick(): Promise<EqPicked | null> {
  return invoke<EqPicked | null>('eq_import_pick')
}

/** Adds a profile with these values and selects it. Without a preamp it gets the automatic one. */
export function eqImport(name: string, picked: EqPicked): Promise<EqProfiles> {
  const { preamp_db, filters } = picked
  return invoke<EqProfiles>('eq_import', { name, preamp_db, filters })
}

/**
 * Lets the user choose a file and writes the profile to it as Equalizer APO text. The profile does
 * not have to be saved. `false` if they cancel. Rejects with a text for the user.
 */
export function eqExport(profile: EqProfile): Promise<boolean> {
  return invoke<boolean>('eq_export', { profile })
}

/** Replaces the profile with the same id. Also renames. */
export function eqSave(profile: EqProfile): Promise<EqProfiles> {
  return invoke<EqProfiles>('eq_save', { profile })
}

/**
 * Writes the values to Equalizer APO without saving them. Does nothing while bypassed or if the
 * profile is not the selected one. Rejects with a text for the user.
 */
export function eqPreview(profile: EqProfile): Promise<void> {
  return invoke<void>('eq_preview', { profile })
}

/** Rejects for the last profile. Deleting the selected one selects a neighbour. */
export function eqDelete(id: string): Promise<EqProfiles> {
  return invoke<EqProfiles>('eq_delete', { id })
}

export function eqSelect(id: string): Promise<EqProfiles> {
  return invoke<EqProfiles>('eq_select', { id })
}

export function eqBypass(on: boolean): Promise<EqProfiles> {
  return invoke<EqProfiles>('eq_bypass', { on })
}

export interface EqCurvePoint {
  /** Hz. */
  freq: number
  gain_db: number
}

/** Mirrors `EqResponse` in `src-tauri/src/eq_profiles.rs`. */
export interface EqResponse {
  /** From 20 Hz to 20 kHz, without the preamp. */
  points: EqCurvePoint[]
  /** The preamp in effect, automatic or manual. */
  preamp_db: number
}

/** The profile does not have to be saved. Rejects with a text if a value is out of range. */
export function eqResponse(profile: EqProfile): Promise<EqResponse> {
  return invoke<EqResponse>('eq_response', { profile })
}

/** The list of headphones in use. Mirrors `autoeq::IndexStatus`. */
export interface AutoEqStatus {
  entries: number
  /** When it was last known to be current, in seconds since 1970. `null` if that was lost. */
  date: number | null
  /** It should have been updated, but that failed. */
  stale: boolean
}

/** One measurement of a headphone. Mirrors `autoeq::Entry`. */
export interface AutoEqEntry {
  name: string
  /** Who measured it. */
  source: string
  /** What it was measured on. */
  rig: string | null
  /** Unique; for `autoeqFetch`. */
  path: string
}

// These three can use the network, one at a time and for up to 30 seconds each. Call them only from
// the AutoEQ search (NFR-6). They reject with a text for the user.

/** Reads the list, or downloads it if there is none, if it is old, or with `refresh`. */
export function autoeqLoad(refresh: boolean): Promise<AutoEqStatus> {
  return invoke<AutoEqStatus>('autoeq_load', { refresh })
}

/** At most 50, best first. */
export function autoeqSearch(query: string): Promise<AutoEqEntry[]> {
  return invoke<AutoEqEntry[]>('autoeq_search', { query })
}

/** Has at least one filter. Adds nothing. */
export function autoeqFetch(path: string): Promise<EqFound> {
  return invoke<EqFound>('autoeq_fetch', { path })
}

export interface SpectrumFrame {
  /** Levels in tenths of a dBFS, lowest band first; -900 is silence. */
  bands: number[]
  /** One for each band, or empty. */
  peaks: number[]
  /** Unix time of the capture, only in debug builds with `RESONANCE_SPECTRUM_TIMING`. */
  sent_ms?: number
}

/** Mirrors `SpectrumConfig` in `src-tauri/src/spectrum.rs`. */
export type SpectrumConfig = Pick<VisualizerSettings, 'bands' | 'decay' | 'peak_hold'>

/**
 * About 125 frames a second, or 5 in silence, until `spectrumUnsubscribe` with the returned id.
 * Replaces the subscriber there was.
 */
export function spectrumSubscribe(
  { bands, decay, peak_hold }: SpectrumConfig,
  onframe: (frame: SpectrumFrame) => void,
): Promise<number> {
  const config = { bands, decay, peak_hold }
  return invoke<number>('spectrum_subscribe', { config, channel: new Channel(onframe) })
}

/** Does nothing if another one has subscribed since. */
export function spectrumUnsubscribe(id: number): Promise<void> {
  return invoke<void>('spectrum_unsubscribe', { id })
}

/** A colour for each theme, as `#rrggbb`. */
export interface Accent {
  dark: string
  light: string
}

/** `null` for a grey cover. Rejects if the hash is not the latest cover or it cannot be read. */
export function coverAccent(hash: string): Promise<Accent | null> {
  return invoke<Accent | null>('cover_accent', { hash })
}

/** Address of the cover with this hash. Only the latest cover is served. */
export function coverUrl(hash: string): string {
  return convertFileSrc(hash, 'cover')
}
