<script lang="ts">
  import { coverUrl, mediaControl, type MediaAction } from './api'
  import { media } from './media.svelte'

  const ERROR_MS = 4000

  const now = $derived(media.current)
  const cover = $derived(now?.cover_hash ? coverUrl(now.cover_hash) : null)
  const playLabel = $derived(now?.playing ? 'Pause' : 'Play')

  let error = $state('')
  let errorTimer: ReturnType<typeof setTimeout> | undefined

  async function control(action: MediaAction) {
    try {
      await mediaControl(action)
    } catch (reason) {
      const text = String(reason)
      error = text.charAt(0).toUpperCase() + text.slice(1)
      clearTimeout(errorTimer)
      errorTimer = setTimeout(() => (error = ''), ERROR_MS)
    }
  }
</script>

<footer aria-label="Player">
  <div class="track">
    <div class="cover" aria-hidden="true">
      <!-- A new element for each cover, so one that failed to load does not hide the next. -->
      {#key cover}
        {#if cover}
          <img
            src={cover}
            alt=""
            onerror={(event) => ((event.currentTarget as HTMLImageElement).hidden = true)}
          />
        {/if}
      {/key}
    </div>
    <div class="text">
      {#if now}
        <span class="title" title={now.title}>{now.title || 'Unknown title'}</span>
        {#if now.artist}
          <span class="artist" title={now.artist}>{now.artist}</span>
        {/if}
      {:else}
        <span class="idle">Nothing playing</span>
      {/if}
    </div>
  </div>

  <div class="controls">
    <button
      type="button"
      aria-label="Previous"
      title="Previous"
      disabled={!now?.can_prev}
      onclick={() => control('prev')}
    >
      <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true">
        <path d="M6 5h2v14H6zM19 5v14L9 12z" />
      </svg>
    </button>
    <button
      type="button"
      aria-label={playLabel}
      title={playLabel}
      disabled={!now?.can_toggle}
      onclick={() => control('toggle')}
    >
      <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true">
        <path d={now?.playing ? 'M7 5h4v14H7zM13 5h4v14h-4z' : 'M8 5l11 7-11 7z'} />
      </svg>
    </button>
    <button
      type="button"
      aria-label="Next"
      title="Next"
      disabled={!now?.can_next}
      onclick={() => control('next')}
    >
      <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true">
        <path d="M16 5h2v14h-2zM5 5l10 7-10 7z" />
      </svg>
    </button>
  </div>

  <div class="extra">
    <span class="error" role="status" title={error}>{error}</span>
    <button type="button" class="eq" disabled>EQ</button>
  </div>
</footer>

<style>
  footer {
    height: 72px;
    flex: none;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    gap: 16px;
    padding: 0 16px;
    background: var(--surface);
    border-top: 1px solid var(--line);
  }

  .track {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .cover {
    width: 44px;
    height: 44px;
    flex: none;
    overflow: hidden;
    border-radius: var(--radius);
    background: var(--raised);
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .artist,
  .idle,
  .error {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .artist,
  .idle,
  .error {
    color: var(--fg-muted);
  }

  .controls {
    display: flex;
    gap: 4px;
  }

  .extra {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 12px;
    min-width: 0;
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

  .eq {
    border: 1px solid var(--line-strong);
  }

  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
