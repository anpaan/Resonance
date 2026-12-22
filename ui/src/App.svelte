<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { media, startMedia } from './lib/media.svelte'
  import NavRail from './lib/NavRail.svelte'
  import PlayerBar from './lib/PlayerBar.svelte'
  import { tabLabels, type Tab } from './lib/tabs'
  import { followCover } from './lib/theme.svelte'
  import NowPlaying from './routes/NowPlaying.svelte'
  import Settings from './routes/Settings.svelte'

  let tab = $state<Tab>('now-playing')

  onMount(() => {
    // Without media the app carries on, showing nothing playing (NFR-4).
    startMedia().catch((error) => console.error('media unavailable', error))
  })

  // Derived, so that other changes to the track do not ask for the accent again.
  const coverHash = $derived(media.current?.cover_hash ?? null)
  $effect(() => {
    const hash = coverHash
    untrack(() => void followCover(hash))
  })

  // Placeholders until the views get their own files (T-023, T-041).
  const emptyText: Record<Exclude<Tab, 'now-playing' | 'settings'>, string> = {
    visualizer: 'The spectrum will appear here.',
    eq: 'Equalizer controls will appear here.',
  }
</script>

<div class="shell">
  <NavRail active={tab} onselect={(next) => (tab = next)} />
  <div class="column">
    <main class={{ tinted: tab === 'now-playing' }}>
      {#if tab === 'now-playing'}
        <NowPlaying />
      {:else if tab === 'settings'}
        <Settings />
      {:else}
        <h1>{tabLabels[tab]}</h1>
        <p class="empty">{emptyText[tab]}</p>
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

  main {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 24px 32px;
  }

  .tinted {
    background: var(--accent-soft);
  }

  main :global(h1) {
    margin: 0 0 16px;
    font-size: 1.7rem;
  }

  .empty {
    color: var(--fg-muted);
  }
</style>
