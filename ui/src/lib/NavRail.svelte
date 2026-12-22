<script lang="ts">
  import { tabLabels, type Tab } from './tabs'

  let { active, onselect }: { active: Tab; onselect: (tab: Tab) => void } = $props()

  const tabs: Tab[] = ['now-playing', 'visualizer', 'eq', 'settings']
</script>

<!-- Its empty part moves the window; the buttons do not (FR-78). -->
<nav aria-label="Main" data-tauri-drag-region>
  {#each tabs as tab (tab)}
    <button
      type="button"
      class={{ bottom: tab === 'settings' }}
      aria-label={tabLabels[tab]}
      title={tabLabels[tab]}
      aria-current={active === tab ? 'page' : undefined}
      onclick={() => onselect(tab)}
    >
      <svg
        viewBox="0 0 24 24"
        width="22"
        height="22"
        fill="none"
        stroke="currentColor"
        stroke-width="1.7"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        {#if tab === 'now-playing'}
          <circle cx="7" cy="18" r="3" /><circle cx="17" cy="16" r="3" /><path d="M10 18V6l10-2v12" />
        {:else if tab === 'visualizer'}
          <path d="M4 20v-6M9 20V6M14 20V10M19 20V4" />
        {:else if tab === 'eq'}
          <path d="M2 15c4 0 4-8 8-8s4 10 7 10 3-4 5-4" />
          <circle cx="10" cy="7" r="1.6" fill="currentColor" />
        {:else}
          <path d="M4 7h9M19 7h1M4 17h1M11 17h9" />
          <circle cx="16" cy="7" r="2.6" /><circle cx="8" cy="17" r="2.6" />
        {/if}
      </svg>
    </button>
  {/each}
</nav>

<style>
  nav {
    width: 64px;
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 8px 0;
    border-right: 1px solid var(--line);
  }

  button {
    width: 48px;
    height: 48px;
    flex: none;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: var(--radius-lg);
    background: transparent;
    color: var(--fg-muted);
    cursor: pointer;
  }

  button:hover {
    background: var(--surface);
  }

  button[aria-current='page'] {
    background: var(--raised);
    color: var(--accent);
  }

  .bottom {
    margin-top: auto;
  }
</style>
