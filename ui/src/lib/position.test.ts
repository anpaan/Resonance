import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { MediaSnapshot } from './api.ts'
import { formatTime, shownPosition } from './position.ts'

const AT = 1_000_000

function snapshot(changes: Partial<MediaSnapshot> = {}): MediaSnapshot {
  return {
    app_id: 'player',
    title: 'Title',
    artist: 'Artist',
    album: 'Album',
    raw_artist: 'Artist',
    raw_album: 'Album',
    duration_ms: 200_000,
    position_ms: 10_000,
    position_ts: AT,
    position_moving: true,
    playing: true,
    can_prev: true,
    can_toggle: true,
    can_next: true,
    cover_hash: null,
    ...changes,
  }
}

test('extrapolates while the position is moving', () => {
  assert.equal(shownPosition(snapshot(), AT + 2500, null).position_ms, 12_500)
})

test('stands still while the position is not moving', () => {
  const still = snapshot({ position_moving: false })
  assert.equal(shownPosition(still, AT + 2500, null).position_ms, 10_000)
})

test('stays within the track', () => {
  assert.equal(shownPosition(snapshot(), AT + 500_000, null).position_ms, 200_000)
  assert.equal(shownPosition(snapshot(), AT - 60_000, null).position_ms, 0)
})

test('has no upper limit while the duration is unknown', () => {
  const unknown = snapshot({ duration_ms: null })
  assert.equal(shownPosition(unknown, AT + 500_000, null).position_ms, 510_000)
})

test('holds through a repeated second until playback catches up', () => {
  const first = shownPosition(snapshot(), AT + 900, null)
  const repeat = snapshot({ position_ts: AT + 1000 })
  const held = shownPosition(repeat, AT + 1000, first)
  assert.equal(held.position_ms, 10_900)
  const stillHeld = shownPosition(repeat, AT + 1500, held)
  assert.equal(stillHeld.position_ms, 10_900)
  assert.equal(shownPosition(repeat, AT + 2250, stillHeld).position_ms, 11_250)
})

test('follows a step back of 1500 ms or more', () => {
  const last = shownPosition(snapshot(), AT + 1500, null)
  assert.equal(shownPosition(snapshot(), AT, last).position_ms, 10_000)
})

test('follows a new track at once', () => {
  const last = shownPosition(snapshot(), AT + 900, null)
  for (const changes of [{ title: 'Other' }, { raw_artist: 'Other' }, { raw_album: 'Other' }]) {
    assert.equal(shownPosition(snapshot(changes), AT, last).position_ms, 10_000)
  }
})

test('shows any value at once while not moving', () => {
  const last = shownPosition(snapshot(), AT + 900, null)
  const paused = snapshot({ position_moving: false, playing: false })
  assert.equal(shownPosition(paused, AT + 900, last).position_ms, 10_000)
})

test('does not hold past a duration that got shorter', () => {
  const last = shownPosition(snapshot(), AT + 1000, null)
  const shorter = snapshot({ duration_ms: 10_500 })
  assert.equal(shownPosition(shorter, AT, last).position_ms, 10_500)
})

test('formats minutes and hours', () => {
  assert.equal(formatTime(0), '0:00')
  assert.equal(formatTime(65_999), '1:05')
  assert.equal(formatTime(3_599_000), '59:59')
  assert.equal(formatTime(3_725_000), '1:02:05')
})
