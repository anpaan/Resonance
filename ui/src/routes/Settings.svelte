<script lang="ts">
  import { appInfo } from '../lib/api'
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

  .about {
    color: var(--fg-secondary);
  }
</style>
