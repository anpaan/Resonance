<!-- One editable number. It looks like text until the pointer or the focus is on it. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { formatDb, formatFreq, formatQ } from './eq-curve'
  import { LIMITS, readNumber, stepNumber, type NumberKind } from './eq-edit'

  interface Props {
    value: number
    kind: NumberKind
    /** For screen readers; names the filter too. */
    label: string
    /** The profile that `value` belongs to. */
    profileId: string
    /** Gets only allowed values that differ from `value`. */
    onchange: (value: number) => void
  }

  let { value, kind, label, profileId, onchange }: Props = $props()

  const id = $props.id()
  const formats = { fc: formatFreq, gain: formatDb, q: formatQ, preamp: formatDb }
  // Another profile can be selected while the user types, and removing this field from the page
  // makes it lose the focus. The text must then not go to that other profile.
  const owner = untrack(() => profileId)

  let input: HTMLInputElement
  /** What the user typed and has not saved; `null` while the field shows `value`. */
  let typed = $state<string | null>(null)
  let invalid = $state(false)

  const limits = $derived(LIMITS[kind])
  const text = $derived(formats[kind](value))

  export function focus(): void {
    input.focus()
  }

  function save(next: number): void {
    if (next !== value && profileId === owner) onchange(next)
  }

  function reset(): void {
    typed = null
    invalid = false
  }

  /** Returns whether the field now shows the saved value. */
  function commit(): boolean {
    // The same text again changes nothing, even if the value has more decimals.
    if (typed !== null && typed.trim() !== text) {
      const next = readNumber(typed, kind)
      if (next === null) return false
      save(next)
    }
    reset()
    return true
  }

  function step(way: 1 | -1, big: boolean): void {
    const from = (typed === null ? null : readNumber(typed, kind)) ?? value
    save(stepNumber(from, kind, way, big))
    reset()
  }

  function onkeydown(event: KeyboardEvent): void {
    // While composing, the keys belong to the input method.
    if (event.isComposing || event.ctrlKey || event.altKey || event.metaKey) return
    switch (event.key) {
      case 'Enter':
        invalid = !commit()
        break
      case 'Escape':
        reset()
        break
      case 'ArrowUp':
        step(1, event.shiftKey)
        break
      case 'ArrowDown':
        step(-1, event.shiftKey)
        break
      default:
        return
    }
    event.preventDefault()
  }
</script>

<span class="field">
  <input
    type="text"
    role="spinbutton"
    autocomplete="off"
    spellcheck="false"
    aria-label={label}
    aria-valuenow={value}
    aria-valuemin={limits.min}
    aria-valuemax={limits.max}
    aria-valuetext={text}
    aria-invalid={invalid}
    aria-describedby={invalid ? id : undefined}
    value={typed ?? text}
    bind:this={input}
    oninput={(event) => {
      typed = event.currentTarget.value
      invalid = false
    }}
    onfocus={() => input.select()}
    onblur={() => {
      if (!commit()) reset()
    }}
    {onkeydown}
  />
  {#if invalid}
    <span class="limits" role="alert" {id}>{limits.text}</span>
  {/if}
</span>

<style>
  .field {
    position: relative;
    display: inline-block;
  }

  input {
    display: block;
    width: 104px;
    height: 28px;
    padding: 0 8px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    text-align: right;
    font-variant-numeric: tabular-nums;
    user-select: text;
  }

  input:hover,
  input:focus {
    border-color: var(--line-strong);
    background: var(--raised);
  }

  /* The border shows the focus here; an outline would touch the next row. */
  input:focus {
    border-color: var(--fg);
    outline: none;
  }

  input[aria-invalid='true'] {
    border-style: dashed;
  }

  /* Above the field, so that it is visible for the last row too. */
  .limits {
    position: absolute;
    z-index: 1;
    right: 0;
    bottom: calc(100% + 4px);
    padding: 4px 8px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    background: var(--raised);
    color: var(--fg);
    font-size: 12px;
    white-space: nowrap;
  }
</style>
