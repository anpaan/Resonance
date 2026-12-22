<script lang="ts">
  import NavRail from './lib/NavRail.svelte'
  import PlayerBar from './lib/PlayerBar.svelte'
  import { tabLabels, type Tab } from './lib/tabs'
  import Settings from './routes/Settings.svelte'

  let tab = $state<Tab>('now-playing')

  // Placeholders until the views get their own files (T-013, T-023, T-041).
  const emptyText: Record<Exclude<Tab, 'settings'>, string> = {
    'now-playing': 'Nothing playing.',
    visualizer: 'The spectrum will appear here.',
    eq: 'Equalizer controls will appear here.',
  }
</script>

<div class="shell">
  <div class="body">
    <NavRail active={tab} onselect={(next) => (tab = next)} />
    <main>
      {#if tab === 'settings'}
        <Settings />
      {:else}
        <h1>{tabLabels[tab]}</h1>
        <p class="empty">{emptyText[tab]}</p>
      {/if}
    </main>
  </div>
  {#if tab !== 'now-playing'}
    <PlayerBar />
  {/if}
</div>

<style>
  .shell {
    height: 100%;
    display: flex;
    flex-direction: column;
  }

  .body {
    flex: 1;
    display: flex;
    min-height: 0;
  }

  main {
    flex: 1;
    min-width: 0;
    overflow: auto;
    padding: 24px 32px;
  }

  main :global(h1) {
    margin: 0 0 16px;
    font-size: 1.7rem;
  }

  .empty {
    color: var(--fg-muted);
  }
</style>
