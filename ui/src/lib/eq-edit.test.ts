import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { EqFilter, EqProfile } from './api.ts'
import {
  addFilter,
  automaticOff,
  automaticOn,
  changeFilter,
  dragFilter,
  LIMITS,
  readNumber,
  removeFilter,
  roundQ,
  setPreamp,
  stepNumber,
  turnQ,
  type NumberKind,
} from './eq-edit.ts'

const PEAK: EqFilter = { enabled: true, kind: 'pk', fc: 105, gain_db: 3, q: 0.71 }
const PASS: EqFilter = { enabled: true, kind: 'lp', fc: 9000, gain_db: 45, q: 0.7 }

/** A decade is 100 pixels wide and 1 dB is 10 pixels high. */
const PLOT = { width: 300, height: 240, range: 12 }

function profile(...filters: EqFilter[]): EqProfile {
  return { id: '1', name: 'Test', preamp_db: -2, auto_preamp: true, filters }
}

test('reads both decimal signs', () => {
  assert.equal(readNumber('62.5', 'fc'), 62.5)
  assert.equal(readNumber('62,5', 'fc'), 62.5)
  assert.equal(readNumber(' .5 ', 'gain'), 0.5)
  assert.equal(readNumber('3.', 'gain'), 3)
})

test('does not guess what a comma before three digits means in a frequency', () => {
  for (const text of ['10,000', '1,000 Hz', '10,000hz', ' 20,000 ']) {
    assert.equal(readNumber(text, 'fc'), null, text)
  }
  assert.equal(readNumber('1,125k', 'fc'), 1125)
  assert.equal(readNumber('1,125 kHz', 'fc'), 1125)
  assert.equal(readNumber('10.000', 'fc'), 10)
  assert.equal(readNumber('100,25', 'fc'), 100.3)
  assert.equal(readNumber('0,707', 'q'), 0.707)
})

test('reads signs, also the minus sign that the app shows', () => {
  for (const text of ['-3.5', '−3.5', '–3,5', '- 3.5 dB']) {
    assert.equal(readNumber(text, 'gain'), -3.5, text)
  }
  assert.equal(readNumber('+3', 'gain'), 3)
  assert.ok(Object.is(readNumber('-0', 'gain'), 0))
})

test('reads units', () => {
  assert.equal(readNumber('100 Hz', 'fc'), 100)
  assert.equal(readNumber('100hz', 'fc'), 100)
  assert.equal(readNumber('100\u00a0Hz', 'fc'), 100)
  assert.equal(readNumber('-3 dB', 'gain'), -3)
  assert.equal(readNumber('-6.3DB', 'preamp'), -6.3)
  for (const text of ['1.5k', '1,5 K', '1.5 kHz', '1.5khz']) {
    assert.equal(readNumber(text, 'fc'), 1500, text)
  }
})

test('rejects what is not a number of this kind', () => {
  const kinds: NumberKind[] = ['fc', 'gain', 'q', 'preamp']
  const rubbish = ['', ' ', '-', '.', 'abc', '1 2', '1.2.3', '1,000.5', '1e3', '--1', 'NaN', 'Infinity']
  for (const kind of kinds) {
    for (const text of rubbish) assert.equal(readNumber(text, kind), null, `${kind} "${text}"`)
  }
  assert.equal(readNumber('100 dB', 'fc'), null)
  assert.equal(readNumber('1k', 'q'), null)
  assert.equal(readNumber('3 Hz', 'gain'), null)
  assert.equal(readNumber('1 constructor', 'q'), null)
})

test('accepts the limits and nothing beyond them', () => {
  const beyond: [NumberKind, string, string][] = [
    ['fc', '9.9', '20000.1'],
    ['gain', '-30.01', '30.01'],
    ['q', '0.099', '100.001'],
    ['preamp', '-60.01', '12.01'],
  ]
  for (const [kind, low, high] of beyond) {
    const { min, max } = LIMITS[kind]
    assert.equal(readNumber(String(min), kind), min)
    assert.equal(readNumber(String(max), kind), max)
    assert.equal(readNumber(low, kind), null)
    assert.equal(readNumber(high, kind), null)
  }
})

test('rounds like the text for Equalizer APO', () => {
  assert.equal(readNumber('62.46', 'fc'), 62.5)
  assert.equal(readNumber('1.23456k', 'fc'), 1234.6)
  assert.equal(readNumber('1.236', 'gain'), 1.24)
  assert.equal(readNumber('-1.236', 'preamp'), -1.24)
  assert.equal(readNumber('0.70711', 'q'), 0.707)
})

test('steps', () => {
  assert.equal(stepNumber(0.2, 'gain', 1, false), 0.3)
  assert.equal(stepNumber(0.1, 'gain', -1, false), 0)
  assert.equal(stepNumber(-6.35, 'preamp', -1, true), -7.35)
  assert.equal(stepNumber(0.71, 'q', 1, false), 0.76)
  assert.equal(stepNumber(0.71, 'q', 1, true), 1.21)
  assert.equal(stepNumber(1000, 'fc', 1, false), 1029.3)
  assert.equal(stepNumber(1000, 'fc', -1, true), 749.2)
})

test('24 frequency steps are an octave', () => {
  let fc = 1000
  for (let i = 0; i < 24; i++) fc = stepNumber(fc, 'fc', 1, false)
  assert.ok(Math.abs(fc - 2000) < 1, String(fc))
})

test('steps stop at the limits', () => {
  for (const kind of ['fc', 'gain', 'q', 'preamp'] as const) {
    const { min, max } = LIMITS[kind]
    assert.equal(stepNumber(max, kind, 1, false), max)
    assert.equal(stepNumber(min, kind, -1, true), min)
    assert.ok(stepNumber(min, kind, 1, false) > min)
    assert.ok(stepNumber(max, kind, -1, false) < max)
  }
  assert.equal(stepNumber(29.95, 'gain', 1, false), 30)
})

test('dragging changes frequency and gain', () => {
  const start: EqFilter = { ...PEAK, fc: 200 }
  assert.deepEqual(dragFilter(start, 100, -30, PLOT), { fc: 2000, gain_db: 6 })
  assert.deepEqual(dragFilter(start, -50, 45, PLOT), { fc: 63.2, gain_db: -1.5 })
})

test('dragging rounds to 3 digits and 0.1 dB', () => {
  assert.deepEqual(dragFilter({ ...PEAK, fc: 200 }, 151, 0.7, PLOT), { fc: 6470, gain_db: 2.9 })
  assert.ok(Object.is(dragFilter(PEAK, 0, 30.2, PLOT).gain_db, 0))
})

test('a direction without a move keeps its exact value', () => {
  const start = { ...PEAK, fc: 1234.5, gain_db: 3.25 }
  assert.deepEqual(dragFilter(start, 0, 0, PLOT), { fc: 1234.5, gain_db: 3.25 })
  assert.equal(dragFilter(start, 0, 10, PLOT).fc, 1234.5)
  assert.equal(dragFilter(start, 10, 0, PLOT).gain_db, 3.25)
})

test('dragging stops at the limits', () => {
  assert.deepEqual(dragFilter(PEAK, 1000, -1000, PLOT), { fc: 20_000, gain_db: 30 })
  assert.deepEqual(dragFilter(PEAK, -1000, 1000, PLOT), { fc: 20, gain_db: -30 })
})

test('dragging starts at the real value of a point at the edge', () => {
  assert.equal(dragFilter({ ...PEAK, gain_db: 20 }, 0, 10, PLOT).gain_db, 19)
  const low = { ...PEAK, fc: 10 }
  assert.equal(dragFilter(low, 100, 0, PLOT).fc, 200)
  assert.equal(dragFilter(low, -5, 0, PLOT).fc, 10)
})

test('dragging a low or high pass keeps its gain', () => {
  assert.deepEqual(dragFilter({ ...PASS, fc: 200 }, 100, -50, PLOT), { fc: 2000, gain_db: 45 })
})

test('the wheel changes Q by a tenth, and back', () => {
  assert.equal(roundQ(turnQ(1, 1)), 1.1)
  assert.equal(roundQ(turnQ(1, -1)), 0.909)
  let q = 0.71
  for (let i = 0; i < 10; i++) q = turnQ(q, 1)
  for (let i = 0; i < 10; i++) q = turnQ(q, -1)
  assert.equal(roundQ(q), 0.71)
})

test('the wheel stops at the limits', () => {
  assert.equal(turnQ(99, 1), 100)
  assert.equal(turnQ(0.101, -5), 0.1)
})

test('adds a filter without effect at the end', () => {
  const old = profile(PEAK)
  assert.deepEqual(addFilter(old).filters, [
    PEAK,
    { enabled: true, kind: 'pk', fc: 1000, gain_db: 0, q: 1 },
  ])
  assert.deepEqual(old, profile(PEAK))
})

test('removes one filter', () => {
  const old = profile(PEAK, PASS, PEAK)
  assert.deepEqual(removeFilter(old, 1), profile(PEAK, PEAK))
  assert.deepEqual(removeFilter(profile(PEAK), 0), profile())
  assert.equal(removeFilter(old, 3), old)
})

test('changes one filter', () => {
  const old = profile(PEAK, PASS)
  assert.deepEqual(changeFilter(old, 0, { gain_db: -1 }), profile({ ...PEAK, gain_db: -1 }, PASS))
  assert.deepEqual(old, profile(PEAK, PASS))
  assert.equal(changeFilter(old, 0, { gain_db: 3 }), old)
  assert.equal(changeFilter(old, 2, { gain_db: 1 }), old)
})

test('a low pass keeps its gain, and another type gets an allowed one', () => {
  const low = changeFilter(profile(PEAK), 0, { kind: 'lp' })
  assert.equal(low.filters[0].gain_db, 3)
  assert.equal(changeFilter(low, 0, { kind: 'pk' }).filters[0].gain_db, 3)
  assert.equal(changeFilter(profile(PASS), 0, { kind: 'hp' }).filters[0].gain_db, 45)
  assert.equal(changeFilter(profile(PASS), 0, { kind: 'hsc' }).filters[0].gain_db, 30)
})

test('turning automatic off starts with the preamp in effect', () => {
  const off = automaticOff(profile(PEAK), -3.004)
  assert.deepEqual(off, { ...profile(PEAK), auto_preamp: false, preamp_db: -3 })
  // The automatic preamp has no limits.
  assert.equal(automaticOff(profile(PEAK), -90).preamp_db, -60)
  assert.ok(Object.is(automaticOff(profile(), -0).preamp_db, 0))
})

test('turning automatic on keeps the manual preamp', () => {
  const manual = { ...profile(PEAK), auto_preamp: false }
  assert.deepEqual(automaticOn(manual), profile(PEAK))
  assert.equal(automaticOn(profile(PEAK)).preamp_db, -2)
})

test('sets the preamp', () => {
  const old = profile()
  assert.equal(setPreamp(old, -5).preamp_db, -5)
  assert.equal(setPreamp(old, -2), old)
})
