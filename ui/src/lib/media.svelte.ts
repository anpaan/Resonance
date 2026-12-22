// The current track, shared by every view. `null` means there is no media.
import { mediaControl, mediaGet, onMediaChanged, type MediaAction, type MediaSnapshot } from './api'

const ERROR_MS = 4000

// Replaced as a whole on each change, never edited.
let current = $state.raw<MediaSnapshot | null>(null)
let started: Promise<void> | undefined
let error = $state('')
let errorTimer: ReturnType<typeof setTimeout> | undefined

export const media = {
  get current(): MediaSnapshot | null {
    return current
  },
  /** Why the last control failed, for a few seconds. Empty otherwise. */
  get error(): string {
    return error
  },
}

export async function controlMedia(action: MediaAction): Promise<void> {
  try {
    await mediaControl(action)
  } catch (reason) {
    const text = String(reason)
    error = text.charAt(0).toUpperCase() + text.slice(1)
    clearTimeout(errorTimer)
    errorTimer = setTimeout(() => (error = ''), ERROR_MS)
  }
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
