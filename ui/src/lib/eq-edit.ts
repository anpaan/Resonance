// Editing an EQ profile: reading and stepping numbers, and changes to a profile.
// A change returns a new profile, or the same object if nothing changes.
import type { EqFilter, EqProfile } from './api.ts'
import {
  dbToY,
  filterPoint,
  hasGain,
  MAX_HZ,
  MIN_HZ,
  xToFreq,
  yToDb,
  type Plot,
} from './eq-curve.ts'

export type NumberKind = 'fc' | 'gain' | 'q' | 'preamp'

interface Limits {
  min: number
  max: number
  /** As in the text for Equalizer APO. */
  decimals: number
  /** For the user. */
  text: string
}

/** Mirrors the limits in `crates/eq/src/lib.rs`. */
export const LIMITS: Record<NumberKind, Limits> = {
  fc: { min: 10, max: 20_000, decimals: 1, text: '10 to 20000 Hz' },
  gain: { min: -30, max: 30, decimals: 2, text: '−30 to 30 dB' },
  q: { min: 0.1, max: 100, decimals: 3, text: '0.1 to 100' },
  preamp: { min: -60, max: 12, decimals: 2, text: '−60 to 12 dB' },
}

/** What may follow the number, in lower case, and its factor. */
const UNITS: Record<NumberKind, Record<string, number>> = {
  fc: { '': 1, hz: 1, k: 1000, khz: 1000 },
  gain: { '': 1, db: 1 },
  q: { '': 1 },
  preamp: { '': 1, db: 1 },
}

function round(value: number, kind: NumberKind): number {
  // `|| 0` turns -0 into 0.
  return Number(value.toFixed(LIMITS[kind].decimals)) || 0
}

/** The nearest allowed value, rounded. */
function fit(value: number, kind: NumberKind): number {
  const { min, max } = LIMITS[kind]
  return round(Math.min(Math.max(value, min), max), kind)
}

/** Reads what the user typed. `null` if it is not a number or out of range. */
export function readNumber(text: string, kind: NumberKind): number | null {
  // "10,000" can mean 10000 or 10.000. With "k" only the second one makes sense.
  if (kind === 'fc' && /,\d{3}(?!\d)/.test(text) && !/k/i.test(text)) return null
  const plain = text.trim().toLowerCase().replace(/[−–]/, '-').replace(',', '.')
  const match = /^([+-]?)\s*(\d+\.?\d*|\.\d+)\s*([a-z]*)$/.exec(plain)
  if (!match) return null
  const [, sign, digits, unit] = match
  if (!Object.hasOwn(UNITS[kind], unit)) return null
  const value = round(Number(sign + digits) * UNITS[kind][unit], kind)
  const { min, max } = LIMITS[kind]
  return value >= min && value <= max ? value : null
}

/** One step up (1) or down (-1), or ten with `big`. Stops at the limits. */
export function stepNumber(value: number, kind: NumberKind, way: 1 | -1, big: boolean): number {
  const steps = way * (big ? 10 : 1)
  if (kind === 'fc') return fit(value * 2 ** (steps / 24), kind)
  return fit(value + steps * (kind === 'q' ? 0.05 : 0.1), kind)
}

/**
 * The values of a filter whose point was dragged by `dx` and `dy` pixels from where it was.
 * A direction without a move keeps its value, even one that is not rounded.
 */
export function dragFilter(
  filter: EqFilter,
  dx: number,
  dy: number,
  plot: Plot,
): Pick<EqFilter, 'fc' | 'gain_db'> {
  let { fc, gain_db } = filter
  // Below 20 Hz the point is at the left edge, and moving further left must not raise it.
  if (dx > 0 || (dx < 0 && fc > MIN_HZ)) {
    const freq = xToFreq(filterPoint(filter, plot).x + dx, plot.width)
    fc = Number(Math.min(Math.max(freq, MIN_HZ), MAX_HZ).toPrecision(3))
  }
  if (dy !== 0 && hasGain(filter)) {
    // From the gain itself: its point can be at the edge of the plot.
    const gain = yToDb(dbToY(gain_db, plot) + dy, plot)
    gain_db = fit(Number(gain.toFixed(1)), 'gain')
  }
  return { fc, gain_db }
}

/** Q after turning the mouse wheel, up for more than 0. Not rounded, so that turns add up. */
export function turnQ(q: number, notches: number): number {
  const { min, max } = LIMITS.q
  return Math.min(Math.max(q * 1.1 ** notches, min), max)
}

export function roundQ(q: number): number {
  return round(q, 'q')
}

/** Adds a filter at the end that does not change the sound. */
export function addFilter(profile: EqProfile): EqProfile {
  const filter: EqFilter = { enabled: true, kind: 'pk', fc: 1000, gain_db: 0, q: 1 }
  return { ...profile, filters: [...profile.filters, filter] }
}

export function removeFilter(profile: EqProfile, index: number): EqProfile {
  if (!profile.filters[index]) return profile
  return { ...profile, filters: profile.filters.filter((_, i) => i !== index) }
}

export function changeFilter(
  profile: EqProfile,
  index: number,
  values: Partial<EqFilter>,
): EqProfile {
  const old = profile.filters[index]
  if (!old) return profile
  const next = { ...old, ...values }
  // The gain of a low or high pass has no limits, but it counts again after a change of the type.
  if (hasGain(next) && !hasGain(old)) next.gain_db = fit(next.gain_db, 'gain')
  const keys = Object.keys(next) as (keyof EqFilter)[]
  if (keys.every((key) => next[key] === old[key])) return profile
  return { ...profile, filters: profile.filters.with(index, next) }
}

export function setPreamp(profile: EqProfile, db: number): EqProfile {
  return db === profile.preamp_db ? profile : { ...profile, preamp_db: db }
}

export function automaticOn(profile: EqProfile): EqProfile {
  return profile.auto_preamp ? profile : { ...profile, auto_preamp: true }
}

/** `effective` is the automatic preamp until now, so that the volume does not jump. */
export function automaticOff(profile: EqProfile, effective: number): EqProfile {
  return { ...profile, auto_preamp: false, preamp_db: fit(effective, 'preamp') }
}
