// The connection to Equalizer APO, shared by the EQ and Settings tabs.
import { eqRestore, eqSetup, eqStatus, type EqStatus } from './api'

// Replaced as a whole on each change, never edited.
let status = $state.raw<EqStatus | null>(null)
let busy = $state(false)
let error = $state('')
/** Number of the newest call; answers to older ones are dropped. */
let newest = 0

export const eq = {
  /** `null` before the first check and after a failed one. */
  get status(): EqStatus | null {
    return status
  },
  /** A call that the user started is running. */
  get busy(): boolean {
    return busy
  },
  /** Why the last call failed. Empty otherwise. */
  get error(): string {
    return error
  },
}

/**
 * Checks in the background. It does not set `busy`: the click that brings the window to the
 * front also starts a check, and a button disabled at that moment would lose the click.
 */
export async function refreshEq(): Promise<void> {
  if (!busy) await check()
}

export function checkEq(): Promise<void> {
  return whileBusy(check)
}

export function setupEq(): Promise<void> {
  return whileBusy(() => load(eqSetup))
}

export function restoreEq(): Promise<void> {
  return whileBusy(() => load(eqRestore))
}

function check(): Promise<void> {
  return load(eqStatus, () => (status = null))
}

async function whileBusy(work: () => Promise<void>): Promise<void> {
  if (busy) return
  busy = true
  try {
    await work()
  } finally {
    busy = false
  }
}

async function load(call: () => Promise<EqStatus>, onfail?: () => void): Promise<void> {
  const id = ++newest
  try {
    const next = await call()
    if (id !== newest) return
    status = next
    error = ''
  } catch (reason) {
    if (id !== newest) return
    error = String(reason)
    onfail?.()
  }
}
