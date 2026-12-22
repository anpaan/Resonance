<script lang="ts">
  import { coverUrl } from './api'

  // `small` is the player bar thumbnail; `fill` is a square as tall as its container.
  let { hash, size = 'small' }: { hash: string | null; size?: 'small' | 'fill' } = $props()

  const url = $derived(hash ? coverUrl(hash) : null)
</script>

<div class="cover {size}" aria-hidden="true">
  <!-- A new element for each cover, so one that failed to load does not hide the next. -->
  {#key url}
    {#if url}
      <img
        src={url}
        alt=""
        onerror={(event) => ((event.currentTarget as HTMLImageElement).hidden = true)}
      />
    {/if}
  {/key}
</div>

<style>
  .cover {
    flex: none;
    overflow: hidden;
    background: var(--raised);
  }

  .small {
    width: 44px;
    height: 44px;
    border-radius: var(--radius);
  }

  .fill {
    height: 100%;
    aspect-ratio: 1;
    border-radius: var(--radius-lg);
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
