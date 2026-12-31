import assert from 'node:assert/strict'
import { test } from 'node:test'
import { freqToX } from './eq-curve.ts'
import {
  bandAt,
  bandCentre,
  bandEdge,
  bandText,
  dbTicks,
  edgeToX,
  FLOOR,
  levelToY,
  tooltipPlace,
} from './spectrum.ts'

/** Printed by `band_range(i, count)` in `crates/audio-capture`: i, count, lower and upper edge. */
const FROM_RUST = [
  [0, 32, 20, 24.818754],
  [31, 32, 16116.844, 20000],
  [0, 64, 20, 22.279476],
  [1, 64, 22.279476, 24.818754],
  [36, 64, 973.935, 1084.9382],
  [63, 64, 17953.742, 20000],
  [50, 96, 730.34814, 784.83795],
  [95, 96, 18611.438, 20000],
  [0, 128, 20, 21.108992],
  [77, 128, 1275.6088, 1346.3408],
  [127, 128, 18949.27, 20000],
]

function assertClose(actual: number, expected: number, tolerance = 1e-5): void {
  const wrong = Math.abs(actual - expected) > Math.abs(expected) * tolerance
  assert.ok(!wrong, `${actual} instead of ${expected}`)
}

test('edges and centres are those of the capture', () => {
  for (const [i, count, low, high] of FROM_RUST) {
    assertClose(bandEdge(i, count), low)
    assertClose(bandEdge(i + 1, count), high)
    assertClose(bandCentre(i, count), Math.sqrt(low * high))
  }
})

test('bands are where the frequency axis says', () => {
  for (const [i, count, low] of FROM_RUST) {
    assert.ok(Math.abs(edgeToX(i, count, 900) - freqToX(low, 900)) < 0.01)
  }
  assert.equal(edgeToX(64, 64, 900), 900)
})

test('levels go from the top to the bottom', () => {
  for (const range of [60, 75, 90]) {
    assert.equal(levelToY(3, range, 300) + 0, 0)
    assert.equal(levelToY(0, range, 300) + 0, 0)
    assert.equal(levelToY(-range * 5, range, 300), 150)
    assert.equal(levelToY(-range * 10 + 1, range, 300) < 300, true)
    assert.equal(levelToY(-range * 10, range, 300), 300)
    assert.equal(levelToY(-range * 10 - 1, range, 300), 300)
    assert.equal(levelToY(FLOOR, range, 300), 300)
  }
  assert.equal(levelToY(-300, 60, 300), 150)
  assert.equal(levelToY(-300, 75, 300), 120)
  assert.equal(levelToY(-300, 90, 300), 100)
})

test('grid lines every 15 dB, down to the end of the range', () => {
  assert.deepEqual(dbTicks(60), [0, -15, -30, -45, -60])
  assert.deepEqual(dbTicks(75), [0, -15, -30, -45, -60, -75])
  assert.deepEqual(dbTicks(90), [0, -15, -30, -45, -60, -75, -90])
})

test('the band under the pointer, at both ends too', () => {
  assert.equal(bandAt(0, 64, 640), 0)
  assert.equal(bandAt(9.9, 64, 640), 0)
  assert.equal(bandAt(10, 64, 640), 1)
  assert.equal(bandAt(639.9, 64, 640), 63)
  assert.equal(bandAt(640, 64, 640), 63)
  assert.equal(bandAt(-3, 64, 640), 0)
  assert.equal(bandAt(700, 64, 640), 63)
})

test('texts of the tooltip', () => {
  const levels = new Array<number>(64).fill(-344)
  assert.equal(bandText(36, levels), '1.03 kHz, −34 dB')
  assert.equal(bandText(0, levels), '21.1 Hz, −34 dB')
  assert.equal(bandText(35, levels), '923 Hz, −34 dB')
  assert.equal(bandText(63, levels), '18.9 kHz, −34 dB')
  levels[0] = -2
  assert.equal(bandText(0, levels), '21.1 Hz, 0 dB')
  levels[0] = FLOOR + 1
  assert.equal(bandText(0, levels), '21.1 Hz, −90 dB')
  levels[0] = FLOOR
  assert.equal(bandText(0, levels), '21.1 Hz, silence')
})

test('the tooltip stays inside the plot', () => {
  const tip = { width: 120, height: 28 }
  const plot = { width: 600, height: 300 }
  assert.deepEqual(tooltipPlace({ x: 100, y: 200 }, tip, plot), { left: 112, top: 160 })
  assert.deepEqual(tooltipPlace({ x: 590, y: 200 }, tip, plot), { left: 458, top: 160 })
  assert.deepEqual(tooltipPlace({ x: 0, y: 0 }, tip, plot), { left: 12, top: 0 })
  assert.deepEqual(tooltipPlace({ x: 600, y: 300 }, tip, plot), { left: 468, top: 260 })
})
