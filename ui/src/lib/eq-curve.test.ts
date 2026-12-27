import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { EqCurvePoint, EqFilter } from './api.ts'
import {
  areaPath,
  dbTickLabel,
  dbTicks,
  dbToY,
  filterPoint,
  formatDb,
  formatFreq,
  formatQ,
  freqTickLabel,
  freqToX,
  hasGain,
  linePath,
  rangeDb,
  xToFreq,
  yToDb,
} from './eq-curve.ts'

const PLOT = { width: 300, height: 240, range: 12 }

function filter(changes: Partial<EqFilter> = {}): EqFilter {
  return { enabled: true, kind: 'pk', fc: 1000, gain_db: 0, q: 1, ...changes }
}

/** One point per decade, so at x = 0, 100, 200 and 300. */
function points(...gains: number[]): EqCurvePoint[] {
  return gains.map((gain_db, i) => ({ freq: 20 * 10 ** i, gain_db }))
}

function near(actual: number, expected: number): void {
  assert.ok(Math.abs(actual - expected) < 1e-9, `${actual}, expected ${expected}`)
}

test('spaces frequencies by their logarithm', () => {
  near(freqToX(20, 300), 0)
  near(freqToX(200, 300), 100)
  near(freqToX(2000, 300), 200)
  near(freqToX(20_000, 300), 300)
})

test('puts 0 dB in the middle and gain above it', () => {
  assert.equal(dbToY(12, PLOT), 0)
  assert.equal(dbToY(0, PLOT), 120)
  assert.equal(dbToY(-12, PLOT), 240)
})

test('turns pixels back into values', () => {
  for (const freq of [20, 105, 1000, 20_000]) near(xToFreq(freqToX(freq, 300), 300) / freq, 1)
  for (const db of [12, 3.3, 0, -12, -20]) near(yToDb(dbToY(db, PLOT), PLOT), db)
})

test('puts the point of a filter at its frequency and gain', () => {
  const point = filterPoint(filter({ fc: 200, gain_db: 6 }), PLOT)
  near(point.x, 100)
  near(point.y, 60)
})

test('puts a low or high pass at 0 dB', () => {
  assert.equal(filterPoint(filter({ kind: 'lp', gain_db: 6 }), PLOT).y, 120)
  assert.equal(filterPoint(filter({ kind: 'hp', gain_db: 6 }), PLOT).y, 120)
})

test('keeps points beyond the plot at its edge', () => {
  assert.equal(filterPoint(filter({ fc: 10 }), PLOT).x, 0)
  assert.equal(filterPoint(filter({ gain_db: 20 }), PLOT).y, 0)
  assert.equal(filterPoint(filter({ gain_db: -20 }), PLOT).y, 240)
})

test('has lines from edge to edge, one of them at 0', () => {
  assert.deepEqual(dbTicks(12), [12, 6, 0, -6, -12])
  for (const range of [12, 18, 24, 30]) {
    const ticks = dbTicks(range)
    assert.ok(ticks.includes(0))
    assert.equal(ticks[0], range)
    assert.equal(ticks[ticks.length - 1], -range)
  }
})

test('takes the smallest range that fits the curve', () => {
  assert.equal(rangeDb([], []), 12)
  assert.equal(rangeDb(points(0, 12.000001), []), 12)
  assert.equal(rangeDb(points(0, 12.1), []), 18)
  assert.equal(rangeDb(points(0, 20), []), 24)
  assert.equal(rangeDb(points(0, 25), []), 30)
  assert.equal(rangeDb(points(0, 60), []), 30)
})

test('does not grow for a curve that falls', () => {
  assert.equal(rangeDb(points(0, -80), []), 12)
})

test('fits the gain of enabled filters, up or down', () => {
  assert.equal(rangeDb([], [filter({ gain_db: -20 })]), 24)
  assert.equal(rangeDb([], [filter({ gain_db: 13 })]), 18)
  assert.equal(rangeDb([], [filter({ gain_db: 20, enabled: false })]), 12)
  assert.equal(rangeDb([], [filter({ gain_db: 20, kind: 'lp' })]), 12)
  assert.equal(rangeDb([], [filter({ gain_db: 20, kind: 'hp' })]), 12)
})

test('draws a curve within the plot as it is', () => {
  assert.equal(linePath(points(0, 6), PLOT), 'M0.00 120.00L100.00 60.00')
  assert.equal(
    areaPath(points(0, 6), PLOT),
    'M0.00 120.00L0.00 120.00L100.00 60.00L100.00 120.00Z',
  )
  assert.equal(linePath([], PLOT), '')
  assert.equal(areaPath([], PLOT), '')
})

test('ends the line where it leaves the plot', () => {
  assert.equal(linePath(points(0, -24, -48), PLOT), 'M0.00 120.00L50.00 240.00')
  assert.equal(linePath(points(-24, 0), PLOT), 'M50.00 240.00L100.00 120.00')
})

test('starts a new line where the curve comes back', () => {
  assert.equal(
    linePath(points(0, 24, 0), PLOT),
    'M0.00 120.00L50.00 0.00M150.00 0.00L200.00 120.00',
  )
})

test('crosses the whole plot between two points outside', () => {
  assert.equal(linePath(points(24, -24), PLOT), 'M25.00 0.00L75.00 240.00')
  assert.equal(linePath(points(-24, 24), PLOT), 'M25.00 240.00L75.00 0.00')
})

test('keeps the area within the plot', () => {
  assert.equal(
    areaPath(points(0, -24), PLOT),
    'M0.00 120.00L0.00 120.00L50.00 240.00L100.00 240.00L100.00 120.00Z',
  )
})

test('formats gain with a real minus sign and no minus zero', () => {
  assert.equal(formatDb(-6.3), '−6.3 dB')
  assert.equal(formatDb(3), '3.0 dB')
  assert.equal(formatDb(-2.25), '−2.25 dB')
  assert.equal(formatDb(-0), '0.0 dB')
  assert.equal(formatDb(-0.001), '0.0 dB')
})

test('has no gain for low and high pass', () => {
  assert.equal(hasGain(filter({})), true)
  assert.equal(hasGain(filter({ kind: 'lp' })), false)
  assert.equal(hasGain(filter({ kind: 'hp' })), false)
})

test('formats frequency and Q', () => {
  assert.equal(formatFreq(105), '105 Hz')
  assert.equal(formatFreq(62.5), '62.5 Hz')
  assert.equal(formatFreq(10_000), '10000 Hz')
  assert.equal(formatQ(1), '1.00')
  assert.equal(formatQ(0.707), '0.707')
})

test('labels the axes', () => {
  assert.equal(freqTickLabel(50), '50')
  assert.equal(freqTickLabel(1000), '1k')
  assert.equal(freqTickLabel(20_000), '20k')
  assert.equal(dbTickLabel(-12), '−12')
  assert.equal(dbTickLabel(6), '6')
})
