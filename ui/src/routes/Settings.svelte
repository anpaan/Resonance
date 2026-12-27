<script lang="ts">
  import { onMount } from 'svelte'
  import { appInfo, type EqStatus } from '../lib/api'
  import { eq, refreshEq, restoreEq } from '../lib/eq.svelte'
  import { refreshProfiles } from '../lib/profiles.svelte'
  import {
    fixedAccents,
    setAccent,
    setTheme,
    theme,
    type FixedAccent,
    type Theme,
  } from '../lib/theme.svelte'

  const info = appInfo()

  const choices: { value: Theme; label: string }[] = [
    { value: 'dark', label: 'Dark' },
    { value: 'light', label: 'Light' },
  ]

  const accents: { value: FixedAccent; label: string }[] = [
    { value: 'teal', label: 'Teal' },
    { value: 'amber', label: 'Amber' },
    { value: 'blue', label: 'Blue' },
    { value: 'rose', label: 'Rose' },
  ]

  onMount(() => void refreshEq())

  const canRestore = $derived(eq.status?.state === 'ready' || eq.status?.state === 'other_content')
  let confirming = $state(false)

  function eqText(status: EqStatus): string {
    switch (status.state) {
      case 'not_installed':
        return 'Equalizer APO is not installed.'
      case 'no_include':
        return 'Not connected to Equalizer APO. You can connect in the EQ tab.'
      case 'other_content':
        return 'Connected to Equalizer APO, but another EQ is active too.'
      case 'ready':
        return status.active_exists
          ? 'Connected to Equalizer APO.'
          : 'Connected to Equalizer APO, but a file is missing. You can repair it in the EQ tab.'
    }
  }

  async function restore() {
    await restoreEq()
    confirming = false
    // An error about writing the EQ is gone with the connection.
    await refreshProfiles()
  }

  let themeError = $state('')

  async function choose(next: Theme) {
    themeError = ''
    try {
      await setTheme(next)
    } catch (error) {
      themeError = `Could not change the title bar: ${String(error)}`
    }
  }
</script>

<h1>Settings</h1>

<fieldset>
  <legend>Theme</legend>
  {#each choices as { value, label } (value)}
    <label>
      <input
        type="radio"
        name="theme"
        {value}
        checked={theme.current === value}
        onchange={() => choose(value)}
      />
      {label}
    </label>
  {/each}
</fieldset>
{#if themeError}
  <p role="alert">{themeError}</p>
{/if}

<fieldset>
  <legend>Accent</legend>
  <label>
    <input
      type="radio"
      name="accent"
      value="cover"
      checked={theme.accent === 'cover'}
      onchange={() => setAccent('cover')}
    />
    From album cover
  </label>
  {#each accents as { value, label } (value)}
    <label>
      <input
        type="radio"
        name="accent"
        {value}
        checked={theme.accent === value}
        onchange={() => setAccent(value)}
      />
      <span class="swatch" style:background={fixedAccents[value][theme.current]}></span>
      {label}
    </label>
  {/each}
</fieldset>

{#if theme.unsaved}
  <p role="alert">Could not save this. It will be lost when you close Resonance.</p>
{/if}

<h2>Equalizer</h2>
{#if eq.status}
  <p class="line" role="status">{eqText(eq.status)}</p>
{:else if !eq.error}
  <p class="line" role="status">Checking Equalizer APO…</p>
{/if}
{#if eq.error}
  <p role="alert">{eq.error}</p>
{/if}
{#if canRestore}
  {#if confirming}
    <p class="line">
      Restore the config from before Resonance? The other EQ comes back, and the volume can change.
    </p>
    <div class="actions">
      <button type="button" class="action" disabled={eq.busy} onclick={restore}>Restore</button>
      <button
        type="button"
        class="action"
        disabled={eq.busy}
        onclick={() => (confirming = false)}>Cancel</button
      >
    </div>
  {:else}
    <button type="button" class="action" disabled={eq.busy} onclick={() => (confirming = true)}>
      Restore previous config
    </button>
  {/if}
{/if}

<h2>About</h2>
{#await info then { name, version }}
  <p class="about">{name} {version}</p>
{:catch error}
  <p role="alert">Could not reach the app core: {String(error)}</p>
{/await}

<style>
  fieldset {
    display: flex;
    flex-wrap: wrap;
    gap: 0 24px;
    max-width: 640px;
    margin: 0 0 16px;
    padding: 8px 16px 12px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-lg);
  }

  label {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    cursor: pointer;
  }

  input {
    accent-color: var(--fg);
  }

  .swatch {
    width: 14px;
    height: 14px;
    border-radius: 50%;
  }

  h2 {
    margin: 32px 0 8px;
    font-size: 1.15rem;
  }

  .line,
  .about {
    max-width: 640px;
    color: var(--fg-secondary);
  }

  .actions {
    display: flex;
    gap: 8px;
  }
</style>
