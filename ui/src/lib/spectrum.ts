// Maths and texts of the spectrum: bands, axes and the tooltip. Levels are in tenths of a dBFS.
import { dbTickLabel, MAX_HZ, MIN_HZ } from './eq-curve.ts'

/** Silence. The same as `FLOOR_DB` in `crates/audio-capture`. */
export const FLOOR = -900

/** Lines of the grid in dBFS, from the top down. */
export const DB_TICKS = [0, -15, -30, -45, -60, -75, -90]

/** Lower edge in Hz of band `i` out of `count`; the upper edge is that of band `i + 1`. */
export function bandEdge(i: number, count: number): number {
  return MIN_HZ * (MAX_HZ / MIN_HZ) ** (i / count)
}

export function bandCentre(i: number, count: number): number {
  return bandEdge(i + 0.5, count)
}

/** Bands are equally wide, because they and the axis are logarithmic. */
export function edgeToX(i: number, count: number, width: number): number {
  return (i / count) * width
}

/** From the top. Levels beyond the axis sit at its ends. */
export function levelToY(level: number, height: number): number {
  return (Math.min(Math.max(level, FLOOR), 0) / FLOOR) * height
}

/** The band at `x`; beyond the plot, the one at that end. */
export function bandAt(x: number, count: number, width: number): number {
  const i = Math.floor((x / width) * count)
  return Math.min(Math.max(i, 0), count - 1)
}

const threeDigits = new Intl.NumberFormat('en-US', {
  minimumSignificantDigits: 3,
  maximumSignificantDigits: 3,
  useGrouping: false,
})

function formatCentre(hz: number): string {
  // From 999.5 on, three digits make it 1000.
  return hz < 999.5 ? `${threeDigits.format(hz)} Hz` : `${threeDigits.format(hz / 1000)} kHz`
}

/** Such as "1.02 kHz, −34 dB". */
export function bandText(i: number, levels: number[]): string {
  const level = levels[i]
  const text = level <= FLOOR ? 'silence' : `${dbTickLabel(level / 10)} dB`
  return `${formatCentre(bandCentre(i, levels.length))}, ${text}`
}

/** Left and top of the tooltip: above and right of the pointer, but inside the plot. */
export function tooltipPlace(
  pointer: { x: number; y: number },
  tip: { width: number; height: number },
  plot: { width: number; height: number },
): { left: number; top: number } {
  const GAP = 12
  const right = pointer.x + GAP
  const left = right + tip.width <= plot.width ? right : pointer.x - GAP - tip.width
  const top = pointer.y - GAP - tip.height
  return {
    left: Math.max(Math.min(left, plot.width - tip.width), 0),
    top: Math.max(Math.min(top, plot.height - tip.height), 0),
  }
}
