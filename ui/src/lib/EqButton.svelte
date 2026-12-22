<!-- Turns the EQ on and off from the player (FR-26). -->
<script lang="ts">
  import { eq } from './eq.svelte'
  import { profiles, toggleBypass } from './profiles.svelte'

  const connected = $derived(eq.status?.state === 'ready' || eq.status?.state === 'other_content')
  /** `null` while it is not known. */
  const on = $derived(connected && profiles.state ? !profiles.state.bypass : null)

  const title = $derived.by(() => {
    if (!connected) return 'Set up the EQ in the EQ tab'
    if (on === null) return 'The EQ profiles are not loaded'
    return on ? 'EQ on' : 'EQ bypassed'
  })
</script>

<button
  type="button"
  class={{ on, bypassed: on === false }}
  aria-pressed={on ?? false}
  disabled={on === null}
  {title}
  onclick={() => void toggleBypass()}
>
  EQ
</button>

<style>
  button {
    width: 44px;
    height: 44px;
    flex: none;
    display: grid;
    place-items: center;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: transparent;
    cursor: pointer;
  }

  button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .on {
    color: var(--accent);
  }

  .bypassed {
    color: var(--fg-muted);
    text-decoration: line-through;
  }
</style>
