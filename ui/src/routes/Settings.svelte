<script lang="ts">
  import { onMount } from 'svelte'
  import { appInfo, type EqStatus, type VisualizerSettings } from '../lib/api'
  import { eq, refreshEq, restoreEq } from '../lib/eq.svelte'
  import { refreshProfiles } from '../lib/profiles.svelte'
  import { changeVisualizer, settings } from '../lib/settings.svelte'
  import {
    fixedAccents,
    setAccent,
    setTheme,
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

  type Choices<T> = { value: T; label: string }[]

  const bands: Choices<VisualizerSettings['bands']> = [
    { value: 32, label: '32' },
    { value: 64, label: '64' },
    { value: 96, label: '96' },
    { value: 128, label: '128' },
  ]

  const ranges: Choices<VisualizerSettings['range']> = [
    { value: 60, label: '0 to −60 dB' },
    { value: 75, label: '0 to −75 dB' },
    { value: 90, label: '0 to −90 dB' },
  ]

  const decays: Choices<VisualizerSettings['decay']> = [
    { value: 20, label: 'Slow' },
    { value: 40, label: 'Normal' },
    { value: 80, label: 'Fast' },
  ]

  const peakHolds: Choices<boolean> = [
    { value: true, label: 'On' },
    { value: false, label: 'Off' },
  ]

  const visualizer = $derived(settings.current.visualizer)

  /** Where the last change was; the message about saving is shown there. */
  let changedVisualizer = $state(false)

  function change(next: Partial<VisualizerSettings>) {
    changedVisualizer = true
    changeVisualizer(next)
  }

  function chooseAccent(next: FixedAccent | 'cover') {
    changedVisualizer = false
    setAccent(next)
  }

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
    changedVisualizer = false
    try {
      await setTheme(next)
    } catch (error) {
      themeError = `Could not change the title bar: ${String(error)}`
    }
  }
</script>

{#snippet radios<T extends number | boolean>(
  legend: string,
  name: string,
  options: Choices<T>,
  current: T,
  choose: (value: T) => void,
)}
  <fieldset>
    <legend>{legend}</legend>
    {#each options as { value, label } (value)}
      <label>
        <input
          type="radio"
          {name}
          value={String(value)}
          checked={current === value}
          onchange={() => choose(value)}
        />
        {label}
      </label>
    {/each}
  </fieldset>
{/snippet}

{#snippet notSaved()}
  <p role="alert">Could not save this. It will be lost when you close Resonance.</p>
{/snippet}

<h1>Settings</h1>

<fieldset>
  <legend>Theme</legend>
  {#each choices as { value, label } (value)}
    <label>
      <input
        type="radio"
        name="theme"
        {value}
        checked={settings.current.theme === value}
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
      checked={settings.current.accent === 'cover'}
      onchange={() => chooseAccent('cover')}
    />
    From album cover
  </label>
  {#each accents as { value, label } (value)}
    <label>
      <input
        type="radio"
        name="accent"
        {value}
        checked={settings.current.accent === value}
        onchange={() => chooseAccent(value)}
      />
      <span class="swatch" style:background={fixedAccents[value][settings.current.theme]}></span>
      {label}
    </label>
  {/each}
</fieldset>

{#if settings.unsaved && !changedVisualizer}
  {@render notSaved()}
{/if}

<h2>Visualizer</h2>
{@render radios('Bands', 'bands', bands, visualizer.bands, (value) => change({ bands: value }))}
{@render radios('Range', 'range', ranges, visualizer.range, (value) => change({ range: value }))}
{@render radios('Fall speed', 'decay', decays, visualizer.decay, (value) =>
  change({ decay: value }),
)}
{@render radios('Peak hold', 'peak_hold', peakHolds, visualizer.peak_hold, (value) =>
  change({ peak_hold: value }),
)}
{#if settings.unsaved && changedVisualizer}
  {@render notSaved()}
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
