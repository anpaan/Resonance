<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { refreshEq } from './lib/eq.svelte'
  import { media, startMedia } from './lib/media.svelte'
  import NavRail from './lib/NavRail.svelte'
  import PlayerBar from './lib/PlayerBar.svelte'
  import { refreshProfiles } from './lib/profiles.svelte'
  import type { Tab } from './lib/tabs'
  import { followCover } from './lib/theme.svelte'
  import WindowButtons from './lib/WindowButtons.svelte'
  import Eq from './routes/Eq.svelte'
  import NowPlaying from './routes/NowPlaying.svelte'
  import Settings from './routes/Settings.svelte'
  import Visualizer from './routes/Visualizer.svelte'

  let tab = $state<Tab>('now-playing')

  onMount(() => {
    // Without media the app carries on, showing nothing playing (NFR-4).
    startMedia().catch((error) => console.error('media unavailable', error))
    refreshEqAndProfiles()
  })

  function refreshEqAndProfiles(): void {
    void refreshEq()
    void refreshProfiles()
  }

  // Derived, so that other changes to the track do not ask for the accent again.
  const coverHash = $derived(media.current?.cover_hash ?? null)
  $effect(() => {
    const hash = coverHash
    untrack(() => void followCover(hash))
  })
</script>

<!-- The user may have used Peace meanwhile. -->
<svelte:window onfocus={refreshEqAndProfiles} />

<div class="shell">
  <NavRail active={tab} onselect={(next) => (tab = next)} />
  <div class={['column', { tinted: tab === 'now-playing' }]}>
    <div class="strip" data-tauri-drag-region>
      <WindowButtons />
    </div>
    <main>
      {#if tab === 'now-playing'}
        <NowPlaying />
      {:else if tab === 'visualizer'}
        <Visualizer />
      {:else if tab === 'eq'}
        <Eq />
      {:else}
        <Settings />
      {/if}
    </main>
    {#if tab !== 'now-playing'}
      <PlayerBar />
    {/if}
  </div>
</div>

<style>
  .shell {
    height: 100%;
    display: flex;
  }

  .column {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  /* Stands in for the title bar. No colour of its own: the view's background shows. */
  .strip {
    height: 40px;
    flex: none;
    display: flex;
    justify-content: flex-end;
  }

  main {
    flex: 1;
    min-height: 0;
    overflow: auto;
    /* The strip gives most of the top space; 4px keeps a focus ring from being cut. */
    padding: 4px 32px 24px;
  }

  .tinted {
    background: var(--accent-soft);
  }

  main :global(h1) {
    margin: 0 0 16px;
    font-size: 1.7rem;
  }

  main :global(button.action) {
    min-height: 36px;
    padding: 0 16px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--raised);
    cursor: pointer;
  }

  main :global(button.action:disabled) {
    opacity: 0.4;
    cursor: default;
  }
</style>
