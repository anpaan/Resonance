<!-- Says what an EQ from a file or from AutoEQ has, before it is added. -->
<script lang="ts">
  import type { EqFound } from './api'
  import { formatDb } from './eq-curve'

  interface Props {
    eq: EqFound
    /** For `aria-describedby`. */
    id: string
  }

  const SKIPPED_SHOWN = 5

  let { eq, id }: Props = $props()

  const summary = $derived.by(() => {
    const { filters, preamp_db } = eq
    const count = filters.length === 1 ? '1 filter' : `${filters.length || 'No'} filters`
    const preamp = preamp_db === null ? 'automatic preamp' : `preamp ${formatDb(preamp_db)}`
    return `${count}, ${preamp}`
  })
</script>

<div {id}>
  <p>{summary}</p>
  {#if eq.skipped.length > 0}
    <p>{eq.skipped.length === 1 ? '1 line' : `${eq.skipped.length} lines`} cannot be used:</p>
    <ul>
      {#each eq.skipped.slice(0, SKIPPED_SHOWN) as { line, reason } (line)}
        <li>Line {line}: {reason}</li>
      {/each}
      {#if eq.skipped.length > SKIPPED_SHOWN}
        <li>and {eq.skipped.length - SKIPPED_SHOWN} more</li>
      {/if}
    </ul>
  {/if}
</div>

<style>
  div {
    flex-basis: 100%;
    overflow-wrap: anywhere;
    line-height: 1.5;
  }

  p {
    margin: 0;
    color: var(--fg-secondary);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--fg-muted);
  }
</style>
