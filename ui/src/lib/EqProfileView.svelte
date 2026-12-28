<script lang="ts">
  import { tick, untrack } from 'svelte'
  import AutoEqSearch from './AutoEqSearch.svelte'
  import { formatDb } from './eq-curve'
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
  import ResponseCurve from './ResponseCurve.svelte'

  let table = $state<FilterTable>()
  let addButton = $state<HTMLButtonElement>()
  let actions = $state<ProfileActions>()
  let search = $state<AutoEqSearch>()
  /** The AutoEQ search is in place of the curve and the table. */
  let searching = $state(false)

  const profile = $derived(profiles.selected)
  const bypass = $derived(profiles.state?.bypass ?? false)

  /** Index of the filter that the curve and the table mark. */
  let selectedFilter = $state<number | null>(null)
  const profileId = $derived(profile?.id)
  $effect.pre(() => {
    void profileId
    selectedFilter = null
    untrack(closeSearch)
  })

  function openSearch(): void {
    searching = true
    // If it was open already. A new one does this itself.
    search?.focusField()
  }

  function closeSearch(): void {
    if (!searching) return
    searching = false
    void actions?.giveFocusBack()
  }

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
  <ProfileActions
    {profile}
    last={profiles.state.profiles.length === 1}
    onautoeq={openSearch}
    bind:this={actions}
  >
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

  {#if searching}
    <AutoEqSearch onclose={closeSearch} bind:this={search} />
  {:else}
    <!-- A new profile gets new parts, so that nothing typed or dragged for the old one stays. -->
    {#key profile.id}
      <ResponseCurve
        {profile}
        points={profiles.response?.points ?? []}
        {bypass}
        selected={selectedFilter}
        onselect={(index) => (selectedFilter = index)}
      />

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
        <FilterTable
          {profile}
          selected={selectedFilter}
          onselect={(index) => (selectedFilter = index)}
          onlastremoved={() => addButton?.focus()}
          bind:this={table}
        />
      {/if}
    {/key}
  {/if}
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
