<script lang="ts">
  import Cover from './Cover.svelte'
  import { media } from './media.svelte'
  import TrackControls from './TrackControls.svelte'

  const now = $derived(media.current)
</script>

<footer aria-label="Player">
  <div class="track">
    <Cover hash={now?.cover_hash ?? null} />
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

  <TrackControls />

  <div class="extra">
    <span class="error" role="status" title={media.error}>{media.error}</span>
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

  .extra {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .eq {
    width: 44px;
    height: 44px;
    flex: none;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: transparent;
    opacity: 0.4;
  }
</style>
