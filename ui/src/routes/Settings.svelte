<script lang="ts">
  import { appInfo } from '../lib/api'
  import { setTheme, theme, type Theme } from '../lib/theme.svelte'

  const info = appInfo()

  const choices: { value: Theme; label: string }[] = [
    { value: 'dark', label: 'Dark' },
    { value: 'light', label: 'Light' },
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

<h2>About</h2>
{#await info then { name, version }}
  <p class="about">{name} {version}</p>
{:catch error}
  <p role="alert">Could not reach the app core: {String(error)}</p>
{/await}

<style>
  fieldset {
    display: flex;
    gap: 24px;
    max-width: 420px;
    margin: 0;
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

  h2 {
    margin: 32px 0 8px;
    font-size: 1.15rem;
  }

  .about {
    color: var(--fg-secondary);
  }
</style>
