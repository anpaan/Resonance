// The position to show for the current track. Pure, so every view that follows the music agrees.
import type { MediaSnapshot } from './api.ts'

/** A shown position. Pass it back on the next call. */
export interface Shown {
  track: string
  position_ms: number
}

/** A step back smaller than this is a player repeating itself, not a seek. */
const HOLD_MS = 1500

export function shownPosition(snapshot: MediaSnapshot, nowMs: number, last: Shown | null): Shown {
  const track = JSON.stringify([snapshot.title, snapshot.raw_artist, snapshot.raw_album])
  const moving = snapshot.position_moving
  let position = snapshot.position_ms + (moving ? nowMs - snapshot.position_ts : 0)
  if (moving && last?.track === track) {
    const behind = last.position_ms - position
    if (behind > 0 && behind < HOLD_MS) position = last.position_ms
  }
  position = Math.max(0, Math.min(position, snapshot.duration_ms ?? Infinity))
  return { track, position_ms: position }
}

/** `m:ss`, or `h:mm:ss` from one hour. */
export function formatTime(ms: number): string {
  const total = Math.floor(ms / 1000)
  const seconds = String(total % 60).padStart(2, '0')
  const minutes = Math.floor(total / 60)
  if (minutes < 60) return `${minutes}:${seconds}`
  return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, '0')}:${seconds}`
}
