<script module lang="ts">
  // Outside the component, so that the choice outlasts a change of tab.
  let panel = $state<'lyrics' | 'spectrum'>('lyrics')
</script>

<script lang="ts">
  import { untrack } from 'svelte'
  import Cover from '../lib/Cover.svelte'
  import EqButton from '../lib/EqButton.svelte'
  import { media } from '../lib/media.svelte'
  import { formatTime, shownPosition, type Shown } from '../lib/position'
  import { profiles } from '../lib/profiles.svelte'
  import Spectrum from '../lib/Spectrum.svelte'
  import TrackControls from '../lib/TrackControls.svelte'

  const REFRESH_MS = 250

  // Where each label sits on a logarithmic 20 Hz – 20 kHz axis.
  const frequencies = [
    { label: '20', hz: 20 },
    { label: '100', hz: 100 },
    { label: '500', hz: 500 },
    { label: '2k', hz: 2000 },
    { label: '20k Hz', hz: 20000 },
  ].map(({ label, hz }) => ({ label, at: (Math.log10(hz / 20) / 3) * 100 }))

  const now = $derived(media.current)
  const error = $derived(media.error || profiles.problem)

  let shown = $state.raw<Shown | null>(null)

  const position = $derived(shown?.position_ms ?? 0)
  const duration = $derived(now?.duration_ms ?? null)
  const progress = $derived(duration ? (position / duration) * 100 : 0)

  $effect(() => {
    const snapshot = now
    if (!snapshot) {
      shown = null
      return
    }
    const update = () => {
      shown = untrack(() => shownPosition(snapshot, Date.now(), shown))
    }
    update()
    if (!snapshot.position_moving) return

    let timer: ReturnType<typeof setInterval> | undefined
    const follow = () => {
      clearInterval(timer)
      if (document.visibilityState !== 'visible') return
      update()
      timer = setInterval(update, REFRESH_MS)
    }
    untrack(follow)
    document.addEventListener('visibilitychange', follow)
    return () => {
      clearInterval(timer)
      document.removeEventListener('visibilitychange', follow)
    }
  })
</script>

<div class="view">
  <div class="grid">
    <div class="art">
      <Cover hash={now?.cover_hash ?? null} size="fill" />
    </div>

    <div class="meta">
      {#if now}
        <h1 class="title" title={now.title}>{now.title || 'Unknown title'}</h1>
        {#if now.artist}
          <p class="artist" title={now.artist}>{now.artist}</p>
        {/if}
        {#if now.album}
          <p class="album" title={now.album}>{now.album}</p>
        {/if}
      {:else}
        <h1 class="title">Nothing playing</h1>
        <p class="artist wrap">Play something in Apple Music or another player.</p>
      {/if}
    </div>

    <!-- Kept while nothing plays, so the rows do not move. -->
    <div
      class={['bar', { absent: !now }]}
      role="progressbar"
      aria-label="Track position"
      aria-valuemin="0"
      aria-valuemax={duration ?? undefined}
      aria-valuenow={duration ? Math.round(position) : undefined}
      aria-valuetext={formatTime(position)}
    >
      <div class="fill" style:width="{progress}%"></div>
    </div>

    <div class="times">
      {#if now}
        <span>{formatTime(position)}</span>
        {#if duration !== null}
          <span>{formatTime(duration)}</span>
        {/if}
      {/if}
    </div>

    <div class="buttons">
      <TrackControls size="large" />
      <p class="error" role="status" title={error}>{error}</p>
    </div>

    <section class="side" aria-label="Lyrics and spectrum">
      <div class="header">
        <div class="switch" role="group" aria-label="Panel">
          <button
            type="button"
            aria-pressed={panel === 'lyrics'}
            onclick={() => (panel = 'lyrics')}
          >
            Lyrics
          </button>
          <button
            type="button"
            aria-pressed={panel === 'spectrum'}
            onclick={() => (panel = 'spectrum')}
          >
            Spectrum
          </button>
        </div>
        <EqButton />
      </div>
      {#if panel === 'lyrics'}
        <p class="lyrics">Lyrics will appear here.</p>
      {:else}
        <div class="plot"><Spectrum compact /></div>
      {/if}
    </section>

    {#if panel === 'spectrum'}
      <div class="scale" aria-hidden="true">
        {#each frequencies as { label, at }, index (label)}
          <span
            class={{ first: index === 0, last: index === frequencies.length - 1 }}
            style:left="{at}%">{label}</span
          >
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .view {
    height: 100%;
    container-type: inline-size;
  }

  /* Both columns share these rows, which keeps the plot and the progress bar level. */
  .grid {
    --column: clamp(260px, 40cqi, 352px);

    height: 100%;
    display: grid;
    grid-template-columns: var(--column) minmax(0, 1fr);
    grid-template-rows:
      minmax(0, 1fr)
      minmax(0, var(--column)) /* cover: the only row that gives way */
      auto /* title, artist, album */
      auto /* progress bar */
      auto /* times */
      auto /* controls */
      minmax(0, 1fr);
    column-gap: clamp(32px, 5cqi, 56px);
  }

  .art,
  .meta,
  .bar,
  .times,
  .buttons {
    grid-column: 1;
    min-width: 0;
  }

  .art {
    grid-row: 2;
    min-height: 0;
    display: flex;
    justify-content: center;
  }

  .meta {
    grid-row: 3;
    margin: 16px 0 12px;
  }

  .title {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    margin: 0;
    overflow: hidden;
    overflow-wrap: anywhere;
    font-size: 28px;
    font-weight: 600;
    line-height: 34px;
  }

  p {
    margin: 0;
  }

  .artist,
  .album {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .artist {
    color: var(--fg-secondary);
    font-size: 16px;
    line-height: 24px;
  }

  .wrap {
    white-space: normal;
  }

  .album {
    color: var(--fg-muted);
    line-height: 20px;
  }

  .bar {
    grid-row: 4;
    height: 4px;
    overflow: hidden;
    border-radius: 2px;
    background: var(--line-strong);
  }

  .absent {
    visibility: hidden;
  }

  .fill {
    height: 100%;
    background: var(--accent);
  }

  /* One rule for both, so the time labels and the Hz labels stay level. */
  .times,
  .scale {
    grid-row: 5;
    height: 16px;
    margin-top: 8px;
    color: var(--fg-muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    line-height: 16px;
  }

  .times {
    display: flex;
    justify-content: space-between;
  }

  .buttons {
    grid-row: 6;
    position: relative;
    margin-top: 12px;
  }

  /* Out of the flow, so a message does not move anything. */
  .error {
    position: absolute;
    top: 100%;
    width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--fg-muted);
    text-align: center;
    line-height: 20px;
  }

  .side {
    grid-column: 2;
    grid-row: 1 / 5;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .scale {
    grid-column: 2;
    position: relative;
  }

  .scale span {
    position: absolute;
    top: 0;
    white-space: nowrap;
    transform: translateX(-50%);
  }

  .scale .first {
    transform: none;
  }

  .scale .last {
    transform: translateX(-100%);
  }

  .header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .switch {
    display: flex;
    gap: 4px;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
  }

  button {
    border: 0;
    background: transparent;
    cursor: pointer;
  }

  .switch button {
    height: 34px;
    padding: 0 14px;
    border-radius: 8px;
    color: var(--fg-muted);
  }

  .switch button[aria-pressed='true'] {
    background: var(--raised);
    color: var(--fg);
  }

  .lyrics {
    flex: 1;
    display: grid;
    place-items: center;
    color: var(--fg-muted);
  }

  .plot {
    flex: 1;
    min-height: 0;
    margin-top: 16px;
    border-bottom: 1px solid var(--line-strong);
  }
</style>
