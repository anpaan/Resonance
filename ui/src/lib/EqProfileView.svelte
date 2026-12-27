<script lang="ts">
  import { tick } from 'svelte'
  import {
    areaPath,
    dbTickLabel,
    dbTicks,
    dbToY,
    FREQ_TICKS,
    formatDb,
    freqTickLabel,
    freqToX,
    linePath,
    rangeDb,
  } from './eq-curve'
  import { addFilter, setPreamp } from './eq-edit'
  import FilterTable from './FilterTable.svelte'
  import NumberField from './NumberField.svelte'
  import ProfileActions from './ProfileActions.svelte'
  import {
    applyAgain,
    editProfile,
    profiles,
    refreshProfiles,
    selectProfile,
    setAutomaticPreamp,
    toggleBypass,
  } from './profiles.svelte'

  const HEIGHT = 240
  /** Room for the labels around the plot. */
  const SPACE = { left: 52, right: 20, top: 16, bottom: 32 }

  /** Real width of the drawing, so that nothing in it is scaled. */
  let width = $state(0)
  let table = $state<FilterTable>()
  let addButton = $state<HTMLButtonElement>()

  const profile = $derived(profiles.selected)
  const bypass = $derived(profiles.state?.bypass ?? false)
  const points = $derived(profiles.response?.points ?? [])
  const plot = $derived({
    width: Math.max(width - SPACE.left - SPACE.right, 0),
    height: HEIGHT - SPACE.top - SPACE.bottom,
    range: rangeDb(points, profile?.filters ?? []),
  })

  const columns = $derived(FREQ_TICKS.map((freq) => ({ freq, x: freqToX(freq, plot.width) })))
  const rows = $derived(dbTicks(plot.range).map((db) => ({ db, y: dbToY(db, plot) })))

  async function add(): Promise<void> {
    editProfile(addFilter)
    await tick()
    if (profile) table?.focusFrequency(profile.filters.length - 1)
  }

  async function onselect(event: Event & { currentTarget: HTMLSelectElement }): Promise<void> {
    const list = event.currentTarget
    await selectProfile(list.value)
    // After a failed change the list must go back to the profile that is still selected.
    if (!profiles.busy && profiles.state) list.value = profiles.state.selected
  }
</script>

{#if profiles.state && profile}
  <ProfileActions {profile} last={profiles.state.profiles.length === 1}>
    {#snippet header(menu)}
      <header>
        <h1 class="name" title={profile.name}>{profile.name}</h1>
        <label>
          Profile
          <select value={profiles.state?.selected} onchange={onselect}>
            {#each profiles.state?.profiles ?? [] as { id, name } (id)}
              <option value={id}>{name}</option>
            {/each}
          </select>
        </label>
        {@render menu()}
        <button
          type="button"
          class={['action', { bypass }]}
          aria-pressed={!bypass}
          onclick={() => void toggleBypass()}
        >
          {bypass ? 'EQ bypassed' : 'EQ on'}
        </button>
      </header>
    {/snippet}
  </ProfileActions>

  {#if profiles.error}
    <p role="alert">{profiles.error}</p>
  {/if}
  {#if profiles.state.notice}
    <p>{profiles.state.notice}</p>
  {/if}
  {#if profiles.state.apply_error}
    <div class="message">
      <p role="alert">{profiles.state.apply_error}</p>
      <button
        type="button"
        class="action"
        disabled={profiles.busy}
        onclick={() => void applyAgain()}
      >
        Try again
      </button>
    </div>
  {:else if profiles.state.unapplied}
    <div class="message">
      <p>
        Equalizer APO still uses your earlier EQ, not "{profile.name}". Applying it can make the
        sound louder. Turn the volume down first.
      </p>
      <button
        type="button"
        class="action"
        disabled={profiles.busy}
        onclick={() => void applyAgain()}
      >
        Apply
      </button>
    </div>
  {/if}

  <div class="curve" bind:clientWidth={width}>
    <svg
      {width}
      height={HEIGHT}
      role="img"
      aria-label={`Response curve of ${profile.name}, 20 Hz to 20 kHz${bypass ? ', bypassed' : ''}`}
    >
      <g transform={`translate(${SPACE.left} ${SPACE.top})`}>
        {#each columns as { freq, x } (freq)}
          <line class="grid" x1={x} x2={x} y1="0" y2={plot.height} />
          <text {x} y={plot.height + 20} text-anchor="middle">{freqTickLabel(freq)}</text>
        {/each}
        <text x="0" y={plot.height + 20}>Hz</text>
        {#each rows as { db, y } (db)}
          <line class={['grid', { zero: db === 0 }]} x1="0" x2={plot.width} y1={y} y2={y} />
          <text x="-8" {y} dy="0.35em" text-anchor="end">
            {dbTickLabel(db)}{db === plot.range ? ' dB' : ''}
          </text>
        {/each}
        <g class={['response', { bypass }]}>
          <path class="area" d={areaPath(points, plot)} />
          <path class="line" d={linePath(points, plot)} />
        </g>
      </g>
    </svg>
  </div>

  <!-- A new profile gets new fields, so that nothing typed for the old one stays. -->
  {#key profile.id}
    <div class="tools">
      <button type="button" class="action" bind:this={addButton} onclick={() => void add()}>
        Add filter
      </button>
      {#if bypass}
        <span class="note">Preamp 0.0 dB while bypassed</span>
      {/if}
      <label>
        <input
          type="checkbox"
          checked={profile.auto_preamp}
          onchange={(event) => setAutomaticPreamp(event.currentTarget.checked)}
        />
        Automatic preamp
      </label>
      <div class={['preamp', { bypass }]}>
        {#if !profile.auto_preamp}
          <NumberField
            kind="preamp"
            label="Preamp"
            value={profile.preamp_db}
            profileId={profile.id}
            onchange={(db) => editProfile((old) => setPreamp(old, db))}
          />
        {:else if profiles.response}
          <span>{formatDb(profiles.response.preamp_db)}</span>
        {/if}
      </div>
    </div>

    {#if profile.filters.length === 0}
      <p>This profile has no filters.</p>
    {:else}
      <FilterTable {profile} bind:this={table} onlastremoved={() => addButton?.focus()} />
    {/if}
  {/key}
{:else}
  <h1>EQ</h1>
  {#if profiles.error}
    <p role="alert">{profiles.error}</p>
    <button type="button" class="action" onclick={() => void refreshProfiles()}>Try again</button>
  {:else}
    <p>Loading the EQ profiles…</p>
  {/if}
{/if}

<style>
  header {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 16px;
  }

  /* The extra class beats the shell's rule for every h1; the same for the button below. */
  header h1.name {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  label {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--fg-muted);
  }

  select {
    width: 200px;
    height: 36px;
    padding: 0 8px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--raised);
    color: var(--fg);
    font: inherit;
    text-overflow: ellipsis;
    cursor: pointer;
  }

  /* Wide enough for both texts, so that the header does not move. */
  header button {
    flex: none;
    min-width: 122px;
  }

  header button.action.bypass {
    background: transparent;
    color: var(--fg-muted);
  }

  p {
    margin: 0 0 12px;
    color: var(--fg-secondary);
    line-height: 1.5;
  }

  .message {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-bottom: 12px;
  }

  .message p {
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .message button {
    flex: none;
  }

  .curve {
    margin-bottom: 12px;
    overflow: hidden;
    border-radius: var(--radius-lg);
    background: var(--surface);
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

  .response {
    color: var(--accent);
  }

  .response.bypass {
    color: var(--fg-dim);
  }

  .area {
    fill: currentColor;
    fill-opacity: 0.12;
  }

  .line {
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linejoin: round;
  }

  .tools {
    display: flex;
    align-items: center;
    gap: 16px;
    max-width: 720px;
    margin-bottom: 8px;
  }

  .tools button {
    flex: none;
    margin-right: auto;
  }

  .tools input {
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--fg-secondary);
  }

  .tools label {
    cursor: pointer;
  }

  .note {
    color: var(--fg-muted);
  }

  /* As wide as the field, so that nothing moves when it takes the place of the text. */
  .preamp {
    flex: none;
    width: 104px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .preamp.bypass {
    color: var(--fg-dim);
  }

  .preamp span {
    padding-right: 9px;
  }
</style>
