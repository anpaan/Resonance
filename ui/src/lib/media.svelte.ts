// The current track, shared by every view. `null` means there is no media.
import { mediaGet, onMediaChanged, type MediaSnapshot } from './api'

// Replaced as a whole on each change, never edited.
let current = $state.raw<MediaSnapshot | null>(null)
let started: Promise<void> | undefined

export const media = {
  get current(): MediaSnapshot | null {
    return current
  },
}

export function startMedia(): Promise<void> {
  return (started ??= connect())
}

async function connect(): Promise<void> {
  let heard = false
  // Listen before asking, so no change falls between the two.
  await onMediaChanged((snapshot) => {
    heard = true
    current = snapshot
  })
  const first = await mediaGet()
  // An event that arrived meanwhile is newer than the answer.
  if (!heard) current = first
}
