<!--
  Finds a headphone at AutoEQ, shows its EQ and adds it as a profile. Only while this is open does
  the app talk to AutoEQ (NFR-6).
-->
<script module lang="ts">
  import {
    autoeqFetch,
    autoeqLoad,
    autoeqSearch,
    eqResponse,
    type AutoEqEntry,
    type AutoEqStatus,
    type EqCurvePoint,
    type EqFound,
  } from './api'
  import { newestOnly } from './newest-only'

  interface Preview {
    entry: AutoEqEntry
    eq: EqFound
    points: EqCurvePoint[]
  }

  // Here, so that closing and opening the search does not send a second call beside a slow one.
  const searches = newestOnly(autoeqSearch)
  const previews = newestOnly(loadPreview)
  let load: Promise<AutoEqStatus> | null = null

  /** Joins a load that is on its way. */
  function loadOnce(refresh: boolean): Promise<AutoEqStatus> {
    load ??= autoeqLoad(refresh).finally(() => (load = null))
    return load
  }

  async function loadPreview(entry: AutoEqEntry): Promise<Preview> {
    const eq = await autoeqFetch(entry.path)
    const { points } = await eqResponse({
      id: '',
      name: entry.name,
      preamp_db: eq.preamp_db ?? 0,
      auto_preamp: eq.preamp_db === null,
      filters: eq.filters,
    })
    return { entry, eq, points }
  }
</script>

<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte'
  import {
    areaPath,
    dbTickLabel,
    dbTicks,
    dbToY,
    FREQ_TICKS,
    freqTickLabel,
    freqToX,
    linePath,
    rangeDb,
  } from './eq-curve'
  import FoundEq from './FoundEq.svelte'
  import { autoEqName } from './profile-name'
  import { importProfile, reportError } from './profiles.svelte'

  interface Props {
    onclose: () => void
  }

  let { onclose }: Props = $props()

  const SLOW_MS = 300
  const HEIGHT = 180
  /** Room for the labels around the plot. */
  const SPACE = { left: 52, right: 20, top: 12, bottom: 28 }
  const dates = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric' })

  let status = $state.raw<AutoEqStatus | null>(null)
  let loading = $state(false)
  let loadError = $state('')

  let query = $state('')
  let searching = $state(false)
  /** `null` while no query is answered. */
  let results = $state.raw<AutoEqEntry[] | null>(null)
  let searchError = $state('')

  /** Path of the result that the user selected last. */
  let chosen = $state<string | null>(null)
  let fetching = $state(false)
  let fetchError = $state('')
  /** Can still be the one before `chosen`. */
  let preview = $state.raw<Preview | null>(null)

  let name = $state('')
  let saving = false
  let saveError = $state('')
  let destroyed = false

  let field: HTMLInputElement
  let list = $state<HTMLElement>()
  let width = $state(0)

  const slowLoad = slow(() => loading)
  const slowSearch = slow(() => searching)
  const slowFetch = slow(() => fetching)

  const listText = $derived.by(() => {
    if (!status) return ''
    const date = status.date === null ? null : dates.format(status.date * 1000)
    if (!status.stale && date) return `List from ${date}`
    const used = date ? `the one from ${date}` : 'an older list'
    return `Could not update the list. Using ${used}.`
  })

  const plot = $derived({
    width: Math.max(width - SPACE.left - SPACE.right, 0),
    height: HEIGHT - SPACE.top - SPACE.bottom,
    range: preview ? rangeDb(preview.points, preview.eq.filters) : 12,
  })

  const columns = $derived(FREQ_TICKS.map((freq) => ({ freq, x: freqToX(freq, plot.width) })))
  const rows = $derived(dbTicks(plot.range).map((db) => ({ db, y: dbToY(db, plot) })))

  onMount(() => {
    focusField()
    void loadList(false)
  })

  onDestroy(() => {
    destroyed = true
    searches.cancel()
    previews.cancel()
  })

  // When a preview opens or closes, the selected result stays where it is on the screen, as far as
  // all of the preview and its messages can be seen.
  $effect.pre(() => {
    void preview
    void slowFetch.on
    void fetchError
    void saveError
    const button = untrack(() => list?.querySelector<HTMLElement>('[aria-current]'))
    if (!button) return
    const { top } = button.getBoundingClientRect()
    void tick().then(() => {
      if (!button.isConnected) return
      button.closest('main')?.scrollBy(0, button.getBoundingClientRect().top - top)
      button.parentElement?.scrollIntoView({ block: 'nearest' })
    })
  })

  export function focusField(): void {
    field.focus()
  }

  /** On once `waiting` has been true for a moment, so that quick answers do not flicker. */
  function slow(waiting: () => boolean): { readonly on: boolean } {
    let late = $state(false)
    $effect(() => {
      if (!waiting()) return
      const timer = setTimeout(() => (late = true), SLOW_MS)
      return () => {
        clearTimeout(timer)
        late = false
      }
    })
    return {
      get on() {
        return late && waiting()
      },
    }
  }

  async function loadList(refresh: boolean): Promise<void> {
    if (loading) return
    loading = true
    try {
      status = await loadOnce(refresh)
      loadError = ''
    } catch (reason) {
      loadError = String(reason)
    }
    loading = false
    if (destroyed || loadError) return
    // What was typed meanwhile, or the same again in the new list.
    search()
    await tick()
    // "Try again" is gone.
    if (!destroyed && document.activeElement === document.body) focusField()
  }

  function search(): void {
    // Without a list a search would only try to download it again.
    if (!status) return
    const text = query.trim()
    if (!text) {
      searches.cancel()
      searching = false
      searchError = ''
      results = null
      unselect()
      return
    }
    searching = true
    searches.run(text, (answer) => {
      searching = false
      const failed = 'error' in answer
      searchError = failed ? answer.error : ''
      results = failed ? null : answer.value
      if (!results?.some(({ path }) => path === chosen)) unselect()
    })
  }

  function unselect(): void {
    previews.cancel()
    chosen = null
    fetching = false
    fetchError = ''
    preview = null
  }

  function select(entry: AutoEqEntry): void {
    chosen = entry.path
    if (preview?.entry.path === entry.path) {
      // Back from another one that is still loading or failed.
      previews.cancel()
      fetching = false
      fetchError = ''
      return
    }
    fetching = true
    previews.run(entry, (answer) => {
      fetching = false
      saveError = ''
      if ('error' in answer) {
        fetchError = answer.error
        preview = null
      } else {
        fetchError = ''
        preview = answer.value
        name = autoEqName(entry.name, entry.source)
      }
    })
  }

  async function add(event: SubmitEvent): Promise<void> {
    event.preventDefault()
    const current = preview
    if (!current || saving || fetching || !name.trim()) return
    saving = true
    saveError = ''
    const failed = await importProfile(name, { ...current.eq, name })
    saving = false
    if (failed) {
      if (destroyed || preview !== current) reportError(failed)
      else saveError = failed
    } else if (!destroyed) {
      onclose()
    }
  }

  function onkeydown(event: KeyboardEvent): void {
    // While composing, Escape belongs to the input method. The menu and the forms in the header
    // handle their own, and an open list of profiles is closed by the browser.
    if (event.key !== 'Escape' || event.isComposing || event.defaultPrevented) return
    if (event.target instanceof HTMLSelectElement) return
    event.preventDefault()
    onclose()
  }
</script>

<svelte:window {onkeydown} />

<section aria-label="Add from AutoEQ">
  <div class="bar">
    <button type="button" class="action" onclick={onclose}>Back</button>
    <input
      type="text"
      aria-label="Search headphones"
      placeholder="Search headphones, such as HD 600"
      autocomplete="off"
      spellcheck="false"
      bind:value={query}
      bind:this={field}
      oninput={search}
    />
  </div>

  {#if status}
    <div class="line">
      <p class="muted">{listText}</p>
      <!-- Not disabled while loading, which would take the focus away. -->
      <button
        type="button"
        class="link"
        aria-disabled={loading}
        onclick={() => void loadList(true)}
      >
        Refresh
      </button>
    </div>
  {/if}
  {#if loadError}
    <div class="line">
      <p role="alert">{loadError}</p>
      <button type="button" class="action" onclick={() => void loadList(false)}>Try again</button>
    </div>
  {/if}

  <!-- Always there, so that screen readers notice the text. -->
  <p class="status" role="status">
    {#if slowLoad.on || slowSearch.on}
      Loading…
    {:else if results?.length === 0}
      No headphones found.
    {/if}
  </p>
  {#if searchError && !slowSearch.on}
    <p role="alert">{searchError}</p>
  {/if}

  {#if results && !slowSearch.on}
    <ul bind:this={list}>
      {#each results as entry (entry.path)}
        <li class={{ current: entry.path === chosen }}>
          <button
            type="button"
            class="result"
            aria-current={entry.path === chosen ? 'true' : undefined}
            onclick={() => select(entry)}
          >
            <span>{entry.name}</span>
            <span class="muted">{entry.source}{entry.rig ? ` · ${entry.rig}` : ''}</span>
          </button>
          {#if entry.path === chosen && slowFetch.on}
            <p class="inside" role="status">Loading…</p>
          {:else if entry.path === chosen && fetchError}
            <p class="inside" role="alert">{fetchError}</p>
          {:else if preview?.entry.path === entry.path && !slowFetch.on}
            {@render details(preview)}
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#snippet details({ entry, eq, points }: Preview)}
  <div class="inside">
    <div class="curve" bind:clientWidth={width}>
      <svg
        {width}
        height={HEIGHT}
        role="img"
        aria-label={`Response curve for ${entry.name}, 20 Hz to 20 kHz`}
      >
        <g transform={`translate(${SPACE.left} ${SPACE.top})`}>
          {#each columns as { freq, x } (freq)}
            <line class="grid" x1={x} x2={x} y1="0" y2={plot.height} />
            <text {x} y={plot.height + 18} text-anchor="middle">{freqTickLabel(freq)}</text>
          {/each}
          <text x="0" y={plot.height + 18}>Hz</text>
          {#each rows as { db, y } (db)}
            <line class={['grid', { zero: db === 0 }]} x1="0" x2={plot.width} y1={y} y2={y} />
            <text x="-8" {y} dy="0.35em" text-anchor="end">
              {dbTickLabel(db)}{db === plot.range ? ' dB' : ''}
            </text>
          {/each}
          <path class="area" d={areaPath(points, plot)} />
          <path class="response" d={linePath(points, plot)} />
        </g>
      </svg>
    </div>
    <FoundEq {eq} id="autoeq-found" />
    <form aria-label="Add profile" onsubmit={add}>
      <label>
        Name
        <input
          type="text"
          autocomplete="off"
          spellcheck="false"
          aria-describedby="autoeq-found"
          bind:value={name}
        />
      </label>
      <button type="submit" class="action" disabled={fetching || !name.trim()}>Add profile</button>
      {#if saveError}
        <p class="save-error" role="alert">{saveError}</p>
      {/if}
    </form>
  </div>
{/snippet}

<style>
  section {
    max-width: 720px;
    /* The effect above keeps the selected result in place. */
    overflow-anchor: none;
  }

  .bar,
  .line {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .bar {
    margin-bottom: 8px;
  }

  .line {
    margin-bottom: 8px;
  }

  .bar button,
  .line button {
    flex: none;
  }

  input {
    flex: 1;
    min-width: 0;
    height: 36px;
    padding: 0 10px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--raised);
    color: var(--fg);
    user-select: text;
  }

  input::placeholder {
    color: var(--fg-muted);
  }

  p {
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
    color: var(--fg-secondary);
    line-height: 1.5;
  }

  .muted {
    color: var(--fg-muted);
  }

  .link {
    padding: 4px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--fg-secondary);
    text-decoration: underline;
    cursor: pointer;
  }

  .link[aria-disabled='true'] {
    opacity: 0.4;
    cursor: default;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    border-radius: var(--radius);
  }

  li.current {
    background: var(--surface);
  }

  .result {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 12px;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    text-align: left;
    overflow-wrap: anywhere;
    cursor: pointer;
  }

  .result:hover,
  .current .result {
    background: var(--raised);
  }

  /* Inside, so that the neighbours do not cover it. */
  .result:focus-visible {
    outline-offset: -2px;
  }

  .inside {
    padding: 8px 12px 12px;
  }

  .curve {
    overflow: hidden;
  }

  svg {
    display: block;
  }

  text {
    fill: var(--fg-muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .grid {
    stroke: var(--line);
    shape-rendering: crispEdges;
  }

  .grid.zero {
    stroke: var(--fg-dim);
  }

  .area {
    fill: var(--accent);
    fill-opacity: 0.12;
  }

  .response {
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linejoin: round;
  }

  form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    margin-top: 8px;
  }

  label {
    flex: 0 1 440px;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--fg-muted);
  }
</style>
