<script lang="ts">
  import type { EqFilterKind } from './api'
  import {
    areaPath,
    dbTickLabel,
    dbTicks,
    dbToY,
    FREQ_TICKS,
    formatDb,
    formatFreq,
    formatGain,
    formatQ,
    freqTickLabel,
    freqToX,
    linePath,
    rangeDb,
  } from './eq-curve'
  import ProfileActions from './ProfileActions.svelte'
  import {
    applyAgain,
    profiles,
    refreshProfiles,
    selectProfile,
    toggleBypass,
  } from './profiles.svelte'

  const kindLabels: Record<EqFilterKind, string> = {
    pk: 'Peak',
    lsc: 'Low shelf',
    hsc: 'High shelf',
    lp: 'Low pass',
    hp: 'High pass',
  }

  const HEIGHT = 270
  /** Room for the labels around the plot. */
  const SPACE = { left: 52, right: 20, top: 16, bottom: 32 }

  /** Real width of the drawing, so that nothing in it is scaled. */
  let width = $state(0)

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

  const preampText = $derived.by(() => {
    if (bypass) return 'Preamp 0.0 dB while bypassed'
    if (!profiles.response) return ''
    const text = `Preamp ${formatDb(profiles.response.preamp_db)}`
    return profile?.auto_preamp ? `${text}, set automatically` : text
  })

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

  {#if profile.filters.length === 0}
    <p>This profile has no filters.</p>
  {:else}
    <table aria-label="Filters">
      <thead>
        <tr>
          <th scope="col" class="number">No.</th>
          <th scope="col">Type</th>
          <th scope="col" class="number">Frequency</th>
          <th scope="col" class="number">Gain</th>
          <th scope="col" class="number">Q</th>
        </tr>
      </thead>
      <tbody>
        {#each profile.filters as filter, i (i)}
          <tr class={{ off: !filter.enabled }}>
            <td class="number">{i + 1}</td>
            <td>
              {kindLabels[filter.kind]}
              {#if !filter.enabled}<span class="tag">Off</span>{/if}
            </td>
            <td class="number">{formatFreq(filter.fc)}</td>
            <td class="number">{formatGain(filter)}</td>
            <td class="number">{formatQ(filter.q)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <p class="preamp">{preampText}</p>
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
    margin-bottom: 16px;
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

  table {
    width: 100%;
    max-width: 720px;
    margin-bottom: 12px;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }

  th,
  td {
    height: 32px;
    padding: 0 12px;
    border-bottom: 1px solid var(--line);
    text-align: left;
    white-space: nowrap;
  }

  th {
    font-weight: 400;
    color: var(--fg-muted);
  }

  .number {
    text-align: right;
  }

  th:first-child {
    width: 56px;
  }

  .off td {
    color: var(--fg-dim);
  }

  .tag {
    margin-left: 6px;
    padding: 1px 6px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    font-size: 12px;
  }

  .preamp {
    min-height: 1.5em;
    font-variant-numeric: tabular-nums;
  }
</style>
