<!-- New, Import, Export, Rename, Duplicate and Delete: a menu in the header, and a form or question under it. -->
<script module lang="ts">
  /** A file dialog is open, or its file is being read or written. */
  let choosing = false
</script>

<script lang="ts">
  import { onDestroy, tick, type Snippet } from 'svelte'
  import { eqExport, eqImportPick, type EqPicked, type EqProfile } from './api'
  import { formatDb } from './eq-curve'
  import {
    createProfile,
    deleteProfile,
    duplicateProfile,
    importProfile,
    renameProfile,
    reportError,
  } from './profiles.svelte'

  interface Props {
    /** The selected profile. */
    profile: EqProfile
    /** It is the only one. */
    last: boolean
    /** Gets the menu, to place it. */
    header: Snippet<[Snippet]>
  }

  type Panel = {
    /** The profile that was selected when it opened. */
    id: string
  } & ({ kind: 'new' | 'rename' | 'delete' } | { kind: 'import'; picked: EqPicked })

  const SKIPPED_SHOWN = 5

  let { profile, last, header }: Props = $props()

  let open = $state(false)
  let panel = $state.raw<Panel | null>(null)
  let name = $state('')
  let error = $state('')
  let saving = false
  /** Why an import or export failed. Not in `profiles.error`, which a refresh clears. */
  let fileError = $state('')
  /** Id of the profile that was just exported. */
  let exported = $state<string | null>(null)
  let destroyed = false

  let root = $state<HTMLElement>()
  let trigger = $state<HTMLButtonElement>()
  let list = $state<HTMLElement>()
  let field = $state<HTMLInputElement>()
  let cancel = $state<HTMLButtonElement>()

  // Another profile was selected.
  $effect(() => {
    if (panel && panel.id !== profile.id) void closePanel()
    if (exported !== null && exported !== profile.id) exported = null
  })

  onDestroy(() => {
    panel = null
    destroyed = true
  })

  /** Only if the focused element is gone: the user may have moved on to another one. */
  async function giveFocusBack(): Promise<void> {
    await tick()
    if (!document.activeElement || document.activeElement === document.body) trigger?.focus()
  }

  function items(): HTMLButtonElement[] {
    return [...(list?.querySelectorAll<HTMLButtonElement>('button:enabled') ?? [])]
  }

  async function openMenu(): Promise<void> {
    open = true
    await tick()
    items()[0]?.focus()
  }

  async function closeMenu(): Promise<void> {
    open = false
    await giveFocusBack()
  }

  function onmenukey(event: KeyboardEvent): void {
    const all = items()
    const at = all.indexOf(document.activeElement as HTMLButtonElement)
    let next: number
    switch (event.key) {
      case 'ArrowDown':
        next = (at + 1) % all.length
        break
      case 'ArrowUp':
        next = at > 0 ? at - 1 : all.length - 1
        break
      case 'Home':
        next = 0
        break
      case 'End':
        next = all.length - 1
        break
      case 'Escape':
        event.preventDefault()
        void closeMenu()
        return
      case 'Tab':
        // The browser then goes on from the button.
        trigger?.focus()
        open = false
        return
      default:
        return
    }
    event.preventDefault()
    all[next]?.focus()
  }

  function onpointerdown(event: PointerEvent): void {
    if (!open || root?.contains(event.target as Node)) return
    open = false
    // After the browser has moved the focus to what was clicked.
    setTimeout(() => void giveFocusBack())
  }

  function clearMessages(): void {
    fileError = ''
    exported = null
  }

  async function openPanel(next: Panel, suggested = profile.name): Promise<void> {
    open = false
    panel = next
    name = suggested
    error = ''
    clearMessages()
    await tick()
    if (next.kind === 'delete') {
      cancel?.focus()
    } else {
      field?.focus()
      field?.select()
    }
  }

  async function closePanel(): Promise<void> {
    panel = null
    await giveFocusBack()
  }

  /** Runs `use`, which opens a file dialog, unless one is open. */
  async function withFile(use: () => Promise<void>): Promise<void> {
    void closeMenu()
    if (choosing) return
    choosing = true
    panel = null
    clearMessages()
    try {
      await use()
    } catch (reason) {
      if (destroyed) reportError(String(reason))
      else fileError = String(reason)
    } finally {
      choosing = false
    }
  }

  async function importFile(): Promise<void> {
    const picked = await eqImportPick()
    if (picked && !destroyed) {
      await openPanel({ kind: 'import', id: profile.id, picked }, picked.name)
    }
  }

  async function exportFile(): Promise<void> {
    const { id } = profile
    if (await eqExport(profile)) exported = id
  }

  function found({ filters, preamp_db }: EqPicked): string {
    const count = filters.length === 1 ? '1 filter' : `${filters.length || 'No'} filters`
    const preamp = preamp_db === null ? 'automatic preamp' : `preamp ${formatDb(preamp_db)}`
    return `${count}, ${preamp}`
  }

  function duplicate(): void {
    void closeMenu()
    clearMessages()
    void duplicateProfile(profile.id)
  }

  function run(current: Panel): Promise<string> {
    const { id } = current
    switch (current.kind) {
      case 'new':
        return createProfile(name)
      case 'import':
        return importProfile(name, current.picked)
      case 'rename':
        return renameProfile(id, name)
      case 'delete':
        return deleteProfile(id)
    }
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault()
    const current = panel
    if (!current || saving || (current.kind !== 'delete' && !name.trim())) return
    saving = true
    const failed = await run(current)
    saving = false
    if (panel !== current) {
      if (failed) reportError(failed)
    } else if (failed) {
      error = failed
      field?.focus()
    } else {
      await closePanel()
    }
  }

  function onpanelkey(event: KeyboardEvent): void {
    // While composing, Escape belongs to the input method.
    if (event.key !== 'Escape' || event.isComposing) return
    event.preventDefault()
    void closePanel()
  }
</script>

<svelte:window {onpointerdown} />

{#snippet menu()}
  <div class="root" bind:this={root}>
    <button
      type="button"
      class="trigger"
      aria-label="Profile actions"
      title="Profile actions"
      aria-haspopup="menu"
      aria-expanded={open}
      bind:this={trigger}
      onclick={() => void (open ? closeMenu() : openMenu())}
      onkeydown={(event) => {
        if (event.key !== 'ArrowDown') return
        event.preventDefault()
        void openMenu()
      }}
    >
      <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true">
        <circle cx="5" cy="12" r="1.8" /><circle cx="12" cy="12" r="1.8" />
        <circle cx="19" cy="12" r="1.8" />
      </svg>
    </button>
    {#if open}
      <div
        class="menu"
        role="menu"
        tabindex="-1"
        aria-label="Profile actions"
        bind:this={list}
        onkeydown={onmenukey}
      >
        {@render item('New', () => void openPanel({ kind: 'new', id: profile.id }, 'New profile'))}
        {@render item('Import…', () => void withFile(importFile))}
        {@render item('Export…', () => void withFile(exportFile))}
        {@render item('Rename', () => void openPanel({ kind: 'rename', id: profile.id }))}
        {@render item('Duplicate', duplicate)}
        {@render item('Delete', () => void openPanel({ kind: 'delete', id: profile.id }), last)}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet item(label: string, onclick: () => void, disabled = false)}
  <button type="button" role="menuitem" tabindex="-1" {disabled} {onclick}>{label}</button>
{/snippet}

{#snippet file(picked: EqPicked)}
  <div class="found" id="import-found">
    <p>{found(picked)}</p>
    {#if picked.skipped.length > 0}
      <p>{picked.skipped.length === 1 ? '1 line' : `${picked.skipped.length} lines`} cannot be used:</p>
      <ul>
        {#each picked.skipped.slice(0, SKIPPED_SHOWN) as { line, reason } (line)}
          <li>Line {line}: {reason}</li>
        {/each}
        {#if picked.skipped.length > SKIPPED_SHOWN}
          <li>and {picked.skipped.length - SKIPPED_SHOWN} more</li>
        {/if}
      </ul>
    {/if}
  </div>
{/snippet}

{@render header(menu)}

{#if fileError}
  <p class="file-message" role="alert">{fileError}</p>
{/if}
<!-- Always there, so that screen readers notice the text. -->
<p class={{ 'file-message': exported !== null }} role="status">
  {exported === null ? '' : 'Exported.'}
</p>

{#if panel}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <form
    aria-label={{
      new: 'New profile',
      import: 'Import profile',
      rename: 'Rename profile',
      delete: 'Delete profile',
    }[panel.kind]}
    onsubmit={submit}
    onkeydown={onpanelkey}
  >
    {#if panel.kind === 'delete'}
      <p id="delete-question">Delete "{profile.name}"? This cannot be undone.</p>
    {:else}
      <label>
        Name
        <input
          type="text"
          autocomplete="off"
          spellcheck="false"
          aria-describedby={panel.kind === 'import' ? 'import-found' : undefined}
          bind:value={name}
          bind:this={field}
        />
      </label>
    {/if}
    {#if panel.kind === 'import'}
      {@render file(panel.picked)}
    {/if}
    <div class="buttons">
      <button type="submit" class="action" disabled={panel.kind !== 'delete' && !name.trim()}>
        {{ new: 'Save', import: 'Import', rename: 'Save', delete: 'Delete' }[panel.kind]}
      </button>
      <button
        type="button"
        class="action"
        aria-describedby={panel.kind === 'delete' ? 'delete-question' : undefined}
        bind:this={cancel}
        onclick={() => void closePanel()}
      >
        Cancel
      </button>
    </div>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
  </form>
{/if}

<style>
  .root {
    position: relative;
    flex: none;
  }

  .trigger {
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--raised);
    cursor: pointer;
  }

  .menu {
    position: absolute;
    z-index: 1;
    top: calc(100% + 4px);
    right: 0;
    min-width: 160px;
    display: flex;
    flex-direction: column;
    padding: 4px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--raised);
  }

  .menu button {
    height: 36px;
    padding: 0 12px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    text-align: left;
    cursor: pointer;
  }

  .menu button:hover:enabled,
  .menu button:focus {
    background: var(--line-strong);
  }

  /* Inside, so that the menu's edge does not touch it. */
  .menu button:focus-visible {
    outline-offset: -2px;
  }

  .menu button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    margin-bottom: 16px;
  }

  label {
    flex: 0 1 440px;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--fg-muted);
  }

  input {
    flex: 1;
    min-width: 0;
    height: 36px;
    padding: 0 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--raised);
    color: var(--fg);
    user-select: text;
  }

  .buttons {
    flex: none;
    display: flex;
    gap: 8px;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
    color: var(--fg-secondary);
    line-height: 1.5;
  }

  .error,
  .found {
    flex-basis: 100%;
  }

  .file-message {
    margin-bottom: 12px;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-wrap: anywhere;
    color: var(--fg-muted);
    line-height: 1.5;
  }
</style>
