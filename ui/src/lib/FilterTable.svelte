<!-- The filters of the selected profile, each value editable. -->
<script lang="ts">
  import { tick } from 'svelte'
  import type { EqFilter, EqFilterKind, EqProfile } from './api'
  import { hasGain } from './eq-curve'
  import { changeFilter, removeFilter } from './eq-edit'
  import NumberField from './NumberField.svelte'
  import { editProfile } from './profiles.svelte'

  interface Props {
    profile: EqProfile
    /** Index of the selected filter. */
    selected: number | null
    onselect: (index: number | null) => void
    /** The last row was removed while it had the focus. */
    onlastremoved: () => void
  }

  let { profile, selected, onselect, onlastremoved }: Props = $props()

  const kindLabels: Record<EqFilterKind, string> = {
    pk: 'Peak',
    lsc: 'Low shelf',
    hsc: 'High shelf',
    lp: 'Low pass',
    hp: 'High pass',
  }
  const kinds = Object.entries(kindLabels) as [EqFilterKind, string][]

  const frequencies: (NumberField | null)[] = $state([])
  const removers: (HTMLButtonElement | null)[] = $state([])

  export function focusFrequency(index: number): void {
    frequencies[index]?.focus()
  }

  function change(index: number, values: Partial<EqFilter>): void {
    editProfile((old) => changeFilter(old, index, values))
  }

  async function remove(index: number): Promise<void> {
    editProfile((old) => removeFilter(old, index))
    onselect(null)
    await tick()
    // The rows moved up: the next one now has this index.
    if (index < profile.filters.length) removers[index]?.focus()
    else onlastremoved()
  }
</script>

<table aria-label="Filters">
  <thead>
    <tr>
      <th scope="col" class="on">On</th>
      <th scope="col" class="no">No.</th>
      <th scope="col" class="type">Type</th>
      <th scope="col" class="number">Frequency</th>
      <th scope="col" class="number">Gain</th>
      <th scope="col" class="number">Q</th>
      <th scope="col" class="remove" aria-label="Remove"></th>
    </tr>
  </thead>
  <tbody>
    {#each profile.filters as filter, i (i)}
      <tr
        class={{ off: !filter.enabled, selected: i === selected }}
        onfocusin={() => onselect(i)}
      >
        <td class="on">
          <input
            type="checkbox"
            aria-label={`Use filter ${i + 1}`}
            checked={filter.enabled}
            onchange={(event) => change(i, { enabled: event.currentTarget.checked })}
          />
        </td>
        <td class="no">{i + 1}</td>
        <td>
          <select
            aria-label={`Type of filter ${i + 1}`}
            value={filter.kind}
            onchange={(event) => change(i, { kind: event.currentTarget.value as EqFilterKind })}
          >
            {#each kinds as [kind, label] (kind)}
              <option value={kind}>{label}</option>
            {/each}
          </select>
        </td>
        <td class="number">
          <NumberField
            kind="fc"
            label={`Frequency of filter ${i + 1}`}
            value={filter.fc}
            profileId={profile.id}
            onchange={(fc) => change(i, { fc })}
            bind:this={frequencies[i]}
          />
        </td>
        <td class="number">
          {#if hasGain(filter)}
            <NumberField
              kind="gain"
              label={`Gain of filter ${i + 1}`}
              value={filter.gain_db}
              profileId={profile.id}
              onchange={(gain_db) => change(i, { gain_db })}
            />
          {:else}
            <span class="none">–</span>
          {/if}
        </td>
        <td class="number">
          <NumberField
            kind="q"
            label={`Q of filter ${i + 1}`}
            value={filter.q}
            profileId={profile.id}
            onchange={(q) => change(i, { q })}
          />
        </td>
        <td class="remove">
          <button
            type="button"
            aria-label={`Remove filter ${i + 1}`}
            title={`Remove filter ${i + 1}`}
            bind:this={removers[i]}
            onclick={() => void remove(i)}
            onkeydown={(event) => {
              // The focus goes to the next row, so a held key would remove that one too.
              if (event.repeat && event.key === 'Enter') event.preventDefault()
            }}
          >
            <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
              <path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.4" />
            </svg>
          </button>
        </td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  table {
    width: 100%;
    max-width: 720px;
    border-collapse: collapse;
    font-variant-numeric: tabular-nums;
  }

  th,
  td {
    height: 32px;
    padding: 0 4px;
    border-bottom: 1px solid var(--line);
    text-align: left;
    white-space: nowrap;
  }

  th {
    height: 28px;
    font-weight: 400;
    color: var(--fg-muted);
  }

  .on {
    width: 36px;
    text-align: center;
  }

  .no {
    width: 40px;
    padding-right: 12px;
    text-align: right;
  }

  .number {
    text-align: right;
  }

  /* In line with the text in the fields and lists: their padding and border. */
  .type {
    padding-left: 13px;
  }

  th.number {
    padding-right: 13px;
  }

  .none {
    padding-right: 9px;
  }

  .remove {
    width: 40px;
    text-align: right;
  }

  .selected {
    background: var(--accent-soft);
  }

  .off td {
    color: var(--fg-dim);
  }

  input {
    display: block;
    width: 16px;
    height: 16px;
    margin: 0 auto;
    accent-color: var(--fg-secondary);
    cursor: pointer;
  }

  select {
    width: 116px;
    height: 28px;
    padding: 0 4px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  select:hover,
  select:focus {
    border-color: var(--line-strong);
    background: var(--raised);
  }

  select:focus-visible,
  button:focus-visible {
    outline-offset: -2px;
  }

  /* In the list the text must not be dimmed with its row. */
  option {
    background: var(--raised);
    color: var(--fg);
  }

  button {
    width: 28px;
    height: 28px;
    display: inline-grid;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--fg-muted);
    cursor: pointer;
  }

  button:hover {
    background: var(--raised);
    color: var(--fg);
  }
</style>
