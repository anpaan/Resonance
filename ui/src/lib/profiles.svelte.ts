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
import { automaticOff, automaticOn } from './eq-edit'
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

/** The selected profile with the user's edits, until the backend's answer replaces it. */
let draft = $state.raw<EqProfile | null>(null)
/** A save of the draft is in the queue and has not started. It takes later edits along. */
let saveWaits = false
/** Why edits were lost. Kept until all changes have finished. */
let editFailure = ''
/** Puts the exact preamp into the draft; see `setAutomaticPreamp`. */
let exactPreamp: Promise<void> | null = null

/** `key` stands for all values of the profile that it belongs to. */
let response = $state.raw<{ id: string; key: string; value: EqResponse } | null>(null)
let responseError = $state.raw<{ key: string; text: string } | null>(null)
/** Number of the last request for a response, and of the one that is shown. */
let asked = 0
let shown = 0

const stored = $derived(state?.profiles.find((profile) => profile.id === state?.selected) ?? null)
const selected = $derived(stored && draft?.id === stored.id ? draft : stored)
const selectedKey = $derived(selected && keyOf(selected))

export const profiles = {
  /** `null` until the first answer. */
  get state(): EqProfiles | null {
    return state
  },
  /** With the edits that are not saved yet. */
  get selected(): EqProfile | null {
    return selected
  },
  /** Response of `selected`; `null` until it is there. After an edit the last one stays. */
  get response(): EqResponse | null {
    return response && response.id === selected?.id ? response.value : null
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

/** Shows the edit at once and saves it. `edit` returns the same object if nothing changes. */
export function editProfile(edit: (profile: EqProfile) => EqProfile): void {
  if (!selected) return
  const next = edit(selected)
  if (next === selected) return
  if (next.preamp_db !== selected.preamp_db || next.auto_preamp !== selected.auto_preamp) {
    exactPreamp = null
  }
  draft = next
  void loadResponse(next)
  if (saveWaits) return
  saveWaits = true
  void change(saveDraft)
}

/** Off keeps the preamp that was in effect. */
export function setAutomaticPreamp(on: boolean): void {
  if (on) return editProfile(automaticOn)
  const before = selected
  if (!before) return
  const last = profiles.response?.preamp_db ?? before.preamp_db
  const exact = response?.key === selectedKey
  editProfile((profile) => automaticOff(profile, last))
  if (exact) return
  // The response of an edit just before this one is still on its way. The save waits for it.
  const work = eqResponse(before).then(({ preamp_db }) => {
    if (exactPreamp === work && draft?.id === before.id) draft = automaticOff(draft, preamp_db)
  })
  exactPreamp = work
}

/** A step of the queue. */
async function saveDraft(): Promise<EqProfiles | null> {
  try {
    try {
      await exactPreamp
    } finally {
      exactPreamp = null
      // From here on an edit needs a save of its own.
      saveWaits = false
    }
    // An earlier save failed and dropped the edits.
    if (!draft) return null
    // The name can have changed since the edit.
    return await eqSave({ ...draft, name: newestOf(draft.id).name })
  } catch (reason) {
    // Also drops edits made since; their save then finds no draft.
    exactPreamp = null
    draft = null
    state = answered ?? state
    editFailure = error = String(reason)
    if (selected) void loadResponse(selected)
    return null
  }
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

/**
 * Returns why the call failed, or an empty text. `inForm`: the caller shows that itself.
 * `call` gives `null` if it changed nothing.
 */
async function change(call: () => Promise<EqProfiles | null>, inForm = false): Promise<string> {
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
        if (next) answered = next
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
  draft = null
  if (answered) show(answered)
  error = failure || editFailure
  answered = null
  editFailure = ''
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
  const number = ++asked
  if (response?.key === key) {
    shown = number
    return
  }
  try {
    const value = await eqResponse(profile)
    // While a value changes quickly each answer is shown, except one that a newer one overtook.
    if (number < shown) return
    shown = number
    response = { id: profile.id, key, value }
    responseError = null
  } catch (reason) {
    if (number < shown) return
    shown = number
    responseError = { key, text: String(reason) }
  }
}
