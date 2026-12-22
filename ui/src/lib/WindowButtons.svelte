<!-- Minimise, maximise and close: the window has no Windows title bar (FR-78). -->
<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { onMount } from 'svelte'

  const appWindow = getCurrentWindow()

  let maximized = $state(false)
  let inactive = $state(false)

  function report(error: unknown): void {
    console.error('window control failed', error)
  }

  onMount(() => {
    const refresh = () => appWindow.isMaximized().then((value) => (maximized = value), report)
    void refresh()
    // Also covers Win+Up, Snap and a double click on a drag region.
    const unlisten = appWindow.onResized(() => void refresh())
    unlisten.catch(report)
    return () => void unlisten.then((stop) => stop(), report)
  })
</script>

<svelte:window onfocus={() => (inactive = false)} onblur={() => (inactive = true)} />

<!-- Out of the Tab order and never focused, as in other Windows apps. -->
<div class={['buttons', { inactive }]}>
  <button
    type="button"
    tabindex="-1"
    aria-label="Minimise"
    onmousedown={(event) => event.preventDefault()}
    onclick={() => appWindow.minimize().catch(report)}
  >
    <svg viewBox="0 0 10 10" aria-hidden="true" shape-rendering="crispEdges">
      <path d="M0 5.5h10" />
    </svg>
  </button>
  <button
    type="button"
    tabindex="-1"
    aria-label={maximized ? 'Restore' : 'Maximise'}
    onmousedown={(event) => event.preventDefault()}
    onclick={() => appWindow.toggleMaximize().catch(report)}
  >
    <svg viewBox="0 0 10 10" aria-hidden="true" shape-rendering="crispEdges">
      {#if maximized}
        <path d="M0.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" />
      {:else}
        <path d="M0.5 0.5h9v9h-9z" />
      {/if}
    </svg>
  </button>
  <button
    type="button"
    tabindex="-1"
    class="close"
    aria-label="Close"
    onmousedown={(event) => event.preventDefault()}
    onclick={() => appWindow.close().catch(report)}
  >
    <svg viewBox="0 0 10 10" aria-hidden="true">
      <path d="M0.5 0.5l9 9M9.5 0.5l-9 9" />
    </svg>
  </button>
</div>

<style>
  .buttons {
    display: flex;
  }

  button {
    width: 46px;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--fg);
  }

  button:hover {
    background: var(--raised);
  }

  .close:hover {
    background: var(--close);
    color: var(--on-close);
  }

  svg {
    width: 10px;
    height: 10px;
    /* At 125% snapping can push a stroke just outside the box, where it would be cut. */
    overflow: visible;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
  }

  .inactive button:not(:hover) svg {
    opacity: 0.4;
  }
</style>
