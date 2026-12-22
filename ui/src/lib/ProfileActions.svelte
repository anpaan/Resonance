<!-- New, Rename, Duplicate and Delete: a menu in the header, and a form or question under it. -->
<script lang="ts">
  import { onDestroy, tick, type Snippet } from 'svelte'
  import type { EqProfile } from './api'
  import {
    createProfile,
    deleteProfile,
    duplicateProfile,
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

  interface Panel {
    kind: 'new' | 'rename' | 'delete'
    /** The profile that was selected when it opened. */
    id: string
  }

  let { profile, last, header }: Props = $props()

  let open = $state(false)
  let panel = $state.raw<Panel | null>(null)
  let name = $state('')
  let error = $state('')
  let saving = false

  let root = $state<HTMLElement>()
  let trigger = $state<HTMLButtonElement>()
  let list = $state<HTMLElement>()
  let field = $state<HTMLInputElement>()
  let cancel = $state<HTMLButtonElement>()

  // Another profile was selected.
  $effect(() => {
    if (panel && panel.id !== profile.id) void closePanel()
  })

  onDestroy(() => (panel = null))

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

  async function openPanel(kind: Panel['kind']): Promise<void> {
    open = false
    panel = { kind, id: profile.id }
    name = kind === 'new' ? 'New profile' : profile.name
    error = ''
    await tick()
    if (kind === 'delete') {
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

  function duplicate(): void {
    void closeMenu()
    void duplicateProfile(profile.id)
  }

  function run({ kind, id }: Panel): Promise<string> {
    switch (kind) {
      case 'new':
        return createProfile(name)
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
        {@render item('New', () => void openPanel('new'))}
        {@render item('Rename', () => void openPanel('rename'))}
        {@render item('Duplicate', duplicate)}
        {@render item('Delete', () => void openPanel('delete'), last)}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet item(label: string, onclick: () => void, disabled = false)}
  <button type="button" role="menuitem" tabindex="-1" {disabled} {onclick}>{label}</button>
{/snippet}

{@render header(menu)}

{#if panel}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <form
    aria-label={{ new: 'New profile', rename: 'Rename profile', delete: 'Delete profile' }[
      panel.kind
    ]}
    onsubmit={submit}
    onkeydown={onpanelkey}
  >
    {#if panel.kind === 'delete'}
      <p id="delete-question">Delete "{profile.name}"? This cannot be undone.</p>
    {:else}
      <label>
        Name
        <input type="text" autocomplete="off" spellcheck="false" bind:value={name} bind:this={field} />
      </label>
    {/if}
    <div class="buttons">
      <button type="submit" class="action" disabled={panel.kind !== 'delete' && !name.trim()}>
        {panel.kind === 'delete' ? 'Delete' : 'Save'}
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

  .error {
    flex-basis: 100%;
  }
</style>
