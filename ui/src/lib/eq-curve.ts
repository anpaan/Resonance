// Maths and texts of the EQ view: axes, range, paths and number formats.
import type { EqCurvePoint, EqFilter } from './api.ts'

export const MIN_HZ = 20
export const MAX_HZ = 20_000

export const FREQ_TICKS = [50, 100, 200, 500, 1000, 2000, 5000, 10_000, 20_000]

const RANGES_DB = [12, 18, 24, 30]
/** Less than a tenth of a pixel; computation noise must not choose the next range. */
const TOLERANCE_DB = 0.01

/** Size of the plot in pixels, without the labels, and the dB at its top edge. */
export interface Plot {
  width: number
  height: number
  range: number
}

/** Low and high pass have a `gain_db` that does nothing. */
export function hasGain(filter: EqFilter): boolean {
  return filter.kind !== 'lp' && filter.kind !== 'hp'
}

/** The y axis goes from minus this to plus this. */
export function rangeDb(points: EqCurvePoint[], filters: EqFilter[]): number {
  let highest = 0
  for (const point of points) highest = Math.max(highest, point.gain_db)
  for (const filter of filters) {
    if (filter.enabled && hasGain(filter)) highest = Math.max(highest, Math.abs(filter.gain_db))
  }
  return RANGES_DB.find((range) => highest <= range + TOLERANCE_DB) ?? 30
}

/** From the top down. */
export function dbTicks(range: number): number[] {
  const step = range === 30 ? 10 : 6
  const ticks: number[] = []
  for (let db = range; db >= -range; db -= step) ticks.push(db)
  return ticks
}

export function freqToX(freq: number, width: number): number {
  return (Math.log(freq / MIN_HZ) / Math.log(MAX_HZ / MIN_HZ)) * width
}

export function dbToY(db: number, { range, height }: Plot): number {
  return ((range - db) / (2 * range)) * height
}

export function xToFreq(x: number, width: number): number {
  return MIN_HZ * (MAX_HZ / MIN_HZ) ** (x / width)
}

export function yToDb(y: number, { range, height }: Plot): number {
  return range - (y / height) * 2 * range
}

/** Where the point of a filter is. One beyond the plot sits at its edge. */
export function filterPoint(filter: EqFilter, plot: Plot): { x: number; y: number } {
  const x = freqToX(filter.fc, plot.width)
  const y = dbToY(hasGain(filter) ? filter.gain_db : 0, plot)
  return {
    x: Math.min(Math.max(x, 0), plot.width),
    y: Math.min(Math.max(y, 0), plot.height),
  }
}

interface Vertex {
  x: number
  y: number
  /** Beyond the plot, moved to its edge. */
  outside: boolean
}

/** The curve in pixels, with a vertex wherever it crosses the top or bottom edge. */
function clip(points: EqCurvePoint[], plot: Plot): Vertex[] {
  const vertices: Vertex[] = []
  let last: { x: number; y: number } | null = null
  for (const point of points) {
    const x = freqToX(point.freq, plot.width)
    const y = dbToY(point.gain_db, plot)
    if (last) {
      const from = last
      const crossed = [0, plot.height].filter((edge) => (from.y - edge) * (y - edge) < 0)
      if (y < from.y) crossed.reverse()
      for (const edge of crossed) {
        const part = (edge - from.y) / (y - from.y)
        vertices.push({ x: from.x + part * (x - from.x), y: edge, outside: false })
      }
    }
    const inside = Math.min(Math.max(y, 0), plot.height)
    vertices.push({ x, y: inside, outside: y !== inside })
    last = { x, y }
  }
  return vertices
}

function pair({ x, y }: { x: number; y: number }): string {
  return `${x.toFixed(2)} ${y.toFixed(2)}`
}

/** SVG path of the curve. It stops at the plot's edge instead of running along it. */
export function linePath(points: EqCurvePoint[], plot: Plot): string {
  let path = ''
  let drawing = false
  for (const vertex of clip(points, plot)) {
    if (!vertex.outside) path += `${drawing ? 'L' : 'M'}${pair(vertex)}`
    drawing = !vertex.outside
  }
  return path
}

/** SVG path of the area between the curve and 0 dB. */
export function areaPath(points: EqCurvePoint[], plot: Plot): string {
  const vertices = clip(points, plot)
  if (vertices.length === 0) return ''
  const zero = dbToY(0, plot)
  const start = { x: vertices[0].x, y: zero }
  const end = { x: vertices[vertices.length - 1].x, y: zero }
  return `M${[start, ...vertices, end].map(pair).join('L')}Z`
}

function decimals(min: number, max: number): (value: number) => string {
  const format = new Intl.NumberFormat('en-US', {
    minimumFractionDigits: min,
    maximumFractionDigits: max,
    useGrouping: false,
    // No sign for a value that is rounded to 0.
    signDisplay: 'negative',
  })
  return (value) => format.format(value).replace('-', '−')
}

const whole = decimals(0, 0)
const db = decimals(1, 2)
const hz = decimals(0, 2)

export const formatQ = decimals(2, 3)

export function formatDb(value: number): string {
  return `${db(value)} dB`
}

export function formatFreq(value: number): string {
  return `${hz(value)} Hz`
}

export function dbTickLabel(value: number): string {
  return whole(value)
}

export function freqTickLabel(value: number): string {
  return value < 1000 ? whole(value) : `${whole(value / 1000)}k`
}
