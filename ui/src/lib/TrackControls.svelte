<script lang="ts">
  import { controlMedia, media } from './media.svelte'

  let { size = 'small' }: { size?: 'small' | 'large' } = $props()

  const now = $derived(media.current)
  const playLabel = $derived(now?.playing ? 'Pause' : 'Play')
  const icon = $derived(size === 'large' ? 24 : 20)
</script>

<div class="controls {size}">
  <button
    type="button"
    aria-label="Previous"
    title="Previous"
    disabled={!now?.can_prev}
    onclick={() => controlMedia('prev')}
  >
    <svg viewBox="0 0 24 24" width={icon} height={icon} fill="currentColor" aria-hidden="true">
      <path d="M6 5h2v14H6zM19 5v14L9 12z" />
    </svg>
  </button>
  <button
    type="button"
    class="play"
    aria-label={playLabel}
    title={playLabel}
    disabled={!now?.can_toggle}
    onclick={() => controlMedia('toggle')}
  >
    <svg viewBox="0 0 24 24" width={icon} height={icon} fill="currentColor" aria-hidden="true">
      <path d={now?.playing ? 'M7 5h4v14H7zM13 5h4v14h-4z' : 'M8 5l11 7-11 7z'} />
    </svg>
  </button>
  <button
    type="button"
    aria-label="Next"
    title="Next"
    disabled={!now?.can_next}
    onclick={() => controlMedia('next')}
  >
    <svg viewBox="0 0 24 24" width={icon} height={icon} fill="currentColor" aria-hidden="true">
      <path d="M16 5h2v14h-2zM5 5l10 7-10 7z" />
    </svg>
  </button>
</div>

<style>
  .controls {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  button {
    width: 44px;
    height: 44px;
    flex: none;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--fg);
    cursor: pointer;
  }

  .large {
    justify-content: center;
    gap: 16px;
  }

  .large button {
    width: 48px;
    height: 48px;
    border-radius: 50%;
  }

  .large .play {
    width: 60px;
    height: 60px;
    background: var(--fg);
    color: var(--bg);
  }

  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
