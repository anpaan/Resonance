<script lang="ts">
  import { onMount } from 'svelte'
  import EqProfileView from '../lib/EqProfileView.svelte'
  import { checkEq, eq, refreshEq, setupEq } from '../lib/eq.svelte'
  import { refreshProfiles } from '../lib/profiles.svelte'

  const connected = $derived(eq.status?.state === 'ready' && eq.status.active_exists)

  onMount(() => {
    void refreshEq()
    void refreshProfiles()
  })

  async function setUp(): Promise<void> {
    await setupEq()
    // It wrote the selected profile, so an older error may be gone.
    await refreshProfiles()
  }
</script>

<!-- App.svelte checks the connection on focus. -->
<svelte:window onfocus={() => void refreshProfiles()} />

{#snippet action(label: string, run: () => Promise<void>)}
  <button type="button" class="action" disabled={eq.busy} onclick={run}>{label}</button>
{/snippet}

{#snippet volumeWarning()}
  <p class="warning">Sound can get louder. Turn the volume down first.</p>
{/snippet}

{#if connected}
  <EqProfileView />
{:else}
  <h1>EQ</h1>

  <div class="text">
    {#if eq.error}
      <p role="alert">{eq.error}</p>
    {/if}

    {#if !eq.status}
      {#if eq.error}
        {@render action('Check again', checkEq)}
      {:else}
        <p>Checking Equalizer APO…</p>
      {/if}
    {:else if eq.status.state === 'not_installed'}
      <h2>Equalizer APO is not installed</h2>
      <p>
        Equalizer APO is a free program that changes the sound of everything Windows plays. Resonance
        needs it for the EQ.
      </p>
      <p>Install it first, and enable it for your output device when its installer asks. Get it at:</p>
      <p class="address">https://sourceforge.net/projects/equalizerapo/</p>
      {@render action('Check again', checkEq)}
    {:else if eq.status.state === 'no_include' && !eq.status.has_backup}
      <h2>Set up the EQ</h2>
      <p>
        Resonance will take over Equalizer APO from Peace or any other EQ you use. Your old config is
        saved, and you can restore it in Settings.
      </p>
      <p>Your current EQ stops working. Resonance uses its own selected profile instead.</p>
      {@render volumeWarning()}
      {@render action('Set up', setUp)}
    {:else if eq.status.state === 'no_include'}
      <h2>Not connected</h2>
      <p>
        Resonance is not connected to Equalizer APO. Either the previous config was restored, or
        another app such as Peace took over.
      </p>
      <p>Connecting again replaces the current EQ. Its config is saved first.</p>
      {@render volumeWarning()}
      {@render action('Connect again', setUp)}
    {:else if eq.status.state === 'other_content'}
      <h2>Another EQ is active too</h2>
      <p>
        Equalizer APO applies both Resonance and another EQ. Repair keeps only Resonance and saves the
        current config first.
      </p>
      {@render volumeWarning()}
      {@render action('Repair', setUp)}
    {:else}
      <h2>Connected to Equalizer APO</h2>
      <p>The file with the EQ settings is missing, so the EQ does nothing. Repair creates it again.</p>
      {@render action('Repair', setUp)}
    {/if}
  </div>
{/if}

<style>
  .text {
    max-width: 640px;
    color: var(--fg-secondary);
    line-height: 1.5;
  }

  h2 {
    margin: 0 0 8px;
    font-size: 1.15rem;
    color: var(--fg);
  }

  p {
    margin: 0 0 12px;
  }

  .warning {
    font-weight: 600;
    color: var(--fg);
  }

  .address {
    color: var(--fg);
    user-select: text;
  }
</style>
