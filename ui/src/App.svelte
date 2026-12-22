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
  <NavRail active={tab} onselect={(next) => (tab = next)} />
  <div class="column">
    <main>
      {#if tab === 'settings'}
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

  main :global(h1) {
    margin: 0 0 16px;
    font-size: 1.7rem;
  }

  .empty {
    color: var(--fg-muted);
  }
</style>
