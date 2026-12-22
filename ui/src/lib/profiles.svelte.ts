// The EQ profiles, and the response of the selected one.
import {
  eqBypass,
  eqProfiles,
  eqResponse,
  eqSelect,
  type EqProfile,
  type EqProfiles,
  type EqResponse,
} from './api'

// Replaced as a whole on each change, never edited.
let state = $state.raw<EqProfiles | null>(null)
let error = $state('')
/** Changes that the user started and that have not finished. */
let pending = $state(0)
/** Number of the newest call; a refresh that is older than it is dropped. */
let newest = 0
/** Changes run one after the other: the backend does not promise to keep their order. */
let queue: Promise<void> = Promise.resolve()
/** Result of the last finished change. Shown when no other change waits. */
let answered: EqProfiles | null = null
let failure = ''
/** What the user asked for last, while it is on its way. */
let wantedBypass: boolean | null = null

/** `key` tells which profile it belongs to, with all its values. */
let response = $state.raw<{ key: string; value: EqResponse } | null>(null)
let responseError = $state.raw<{ key: string; text: string } | null>(null)
let wantedKey = ''

const selected = $derived(state?.profiles.find((profile) => profile.id === state?.selected) ?? null)
const selectedKey = $derived(selected && keyOf(selected))

export const profiles = {
  /** `null` until the first answer. */
  get state(): EqProfiles | null {
    return state
  },
  get selected(): EqProfile | null {
    return selected
  },
  /** Response of `selected`; `null` until it is there. */
  get response(): EqResponse | null {
    return response?.key === selectedKey ? response.value : null
  },
  /** A change that the user started is running. */
  get busy(): boolean {
    return pending > 0
  },
  /** Why the last call failed. Empty otherwise. */
  get error(): string {
    return error || (responseError?.key === selectedKey ? responseError.text : '')
  },
}

/** Loads in the background, without setting `busy`; see `refreshEq`. */
export async function refreshProfiles(): Promise<void> {
  if (pending > 0) return
  const id = ++newest
  try {
    const next = await eqProfiles()
    if (id === newest) show(next)
  } catch (reason) {
    if (id === newest) error = String(reason)
  }
}

export function selectProfile(id: string): Promise<void> {
  return change(() => eqSelect(id))
}

export function toggleBypass(): Promise<void> {
  const on = !(wantedBypass ?? state?.bypass ?? false)
  wantedBypass = on
  return change(() => eqBypass(on))
}

/** Writes the EQ to Equalizer APO again. */
export async function applyAgain(): Promise<void> {
  if (!state) return
  const { bypass, selected: id } = state
  // While bypassed, selecting writes nothing.
  await change(() => (bypass ? eqBypass(true) : eqSelect(id)))
}

async function change(call: () => Promise<EqProfiles>): Promise<void> {
  newest++
  pending++
  queue = queue.then(call).then(
    (next) => {
      answered = next
      failure = ''
    },
    (reason) => {
      failure = String(reason)
    },
  )
  await queue
  pending--
  // The last of several quick changes shows the result of all.
  if (pending > 0) return
  wantedBypass = null
  if (answered) show(answered)
  error = failure
  answered = null
}

function show(next: EqProfiles): void {
  state = next
  error = ''
  if (selected) void loadResponse(selected)
}

function keyOf(profile: EqProfile): string {
  return JSON.stringify(profile)
}

async function loadResponse(profile: EqProfile): Promise<void> {
  const key = keyOf(profile)
  wantedKey = key
  if (response?.key === key) return
  try {
    const value = await eqResponse(profile)
    if (wantedKey !== key) return
    response = { key, value }
    responseError = null
  } catch (reason) {
    if (wantedKey === key) responseError = { key, text: String(reason) }
  }
}
