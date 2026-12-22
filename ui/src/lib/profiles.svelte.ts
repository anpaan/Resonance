// The EQ profiles, and the response of the selected one.
import {
  eqBypass,
  eqCreate,
  eqDelete,
  eqProfiles,
  eqResponse,
  eqSave,
  eqSelect,
  type EqProfile,
  type EqProfiles,
  type EqResponse,
} from './api'
import { copyName } from './profile-name'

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
  /** For the player: why the last call failed, or why APO does not have the EQ. */
  get problem(): string {
    return profiles.error || (state?.apply_error ?? '')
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

export async function selectProfile(id: string): Promise<void> {
  await change(() => eqSelect(id))
}

export async function toggleBypass(): Promise<void> {
  const on = !(wantedBypass ?? state?.bypass ?? false)
  wantedBypass = on
  await change(() => eqBypass(on))
}

// The next three are for forms. They return an empty text if it worked, and otherwise why not;
// that text is not in `profiles.error`.

/** Adds an empty profile and selects it. */
export function createProfile(name: string): Promise<string> {
  return change(() => addAndSelect(name), true)
}

export function renameProfile(id: string, name: string): Promise<string> {
  return change(async () => eqSave({ ...newestOf(id), name }), true)
}

export function deleteProfile(id: string): Promise<string> {
  return change(() => eqDelete(id), true)
}

/** Adds a copy and selects it. */
export async function duplicateProfile(id: string): Promise<void> {
  await change(async () => addAndSelect(copyName(newestOf(id).name), id))
}

/** Shows the error of a form that is no longer there. */
export function reportError(text: string): void {
  error = text
}

/** Writes the EQ to Equalizer APO again. */
export async function applyAgain(): Promise<void> {
  if (!state) return
  const { bypass, selected: id } = state
  // While bypassed, selecting writes nothing.
  await change(() => (bypass ? eqBypass(true) : eqSelect(id)))
}

/** One step of the queue: creating alone would save another profile as the selected one. */
async function addAndSelect(name: string, from?: string): Promise<EqProfiles> {
  const created = await eqCreate(name, from)
  const added = created.profiles.at(-1)
  if (!added) return created
  try {
    return await eqSelect(added.id)
  } catch (reason) {
    // The profile exists, so a form must not offer to create it again.
    failure = String(reason)
    return created
  }
}

/** The profile as the changes before this one left it. */
function newestOf(id: string): EqProfile {
  const profile = (answered ?? state)?.profiles.find((each) => each.id === id)
  if (!profile) throw 'This EQ profile no longer exists.'
  return profile
}

/** Returns why the call failed, or an empty text. `inForm`: the caller shows that itself. */
async function change(call: () => Promise<EqProfiles>, inForm = false): Promise<string> {
  newest++
  pending++
  let rejected = ''
  queue = queue
    .then(() => {
      failure = ''
      return call()
    })
    .then(
      (next) => {
        answered = next
      },
      (reason) => {
        rejected = String(reason)
        if (!inForm) failure = rejected
      },
    )
  await queue
  pending--
  // The last of several quick changes shows the result of all.
  if (pending > 0) return rejected
  wantedBypass = null
  if (answered) show(answered)
  error = failure
  answered = null
  return rejected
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
