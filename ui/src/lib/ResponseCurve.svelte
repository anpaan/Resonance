<!--
  The response curve with a point for each filter: dragging sets frequency and gain, the mouse
  wheel sets Q. The table is the keyboard way to do the same. Belongs to one profile: use `{#key}`.
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import type { EqCurvePoint, EqFilter, EqProfile } from './api'
  import {
    areaPath,
    dbTickLabel,
    dbTicks,
    dbToY,
    filterPoint,
    FREQ_TICKS,
    freqTickLabel,
    freqToX,
    linePath,
    rangeDb,
  } from './eq-curve'
  import { changeFilter, dragFilter, roundQ, turnQ } from './eq-edit'
  import { endPreview, previewProfile } from './profiles.svelte'

  interface Props {
    profile: EqProfile
    points: EqCurvePoint[]
    bypass: boolean
    /** Index of the selected filter. */
    selected: number | null
    onselect: (index: number) => void
  }

  let { profile, points, bypass, selected, onselect }: Props = $props()

  const HEIGHT = 240
  /** Room for the labels around the plot. */
  const SPACE = { left: 52, right: 20, top: 16, bottom: 32 }
  const WHEEL_END_MS = 400
  // While this is being removed, `profile` can already be the next one.
  const profileId = untrack(() => profile.id)

  interface Drag {
    pointerId: number
    index: number
    /** The filter and the pointer when the point was grabbed. */
    filter: EqFilter
    x: number
    y: number
    /** Where the pointer is now, if that is not handled yet. */
    next: { x: number; y: number } | null
    frame: number
  }

  interface Turn {
    index: number
    /** Not rounded. */
    exact: number
    q: number
    timer: number
  }

  let svg: SVGSVGElement
  /** Real width of the drawing, so that nothing in it is scaled. */
  let width = $state(0)
  let drag = $state.raw<Drag | null>(null)
  let turn: Turn | null = null
  /** Range of the plot during an edit, so that the point stays under the pointer. */
  let heldRange = $state<number | null>(null)

  const plot = $derived({
    width: Math.max(width - SPACE.left - SPACE.right, 0),
    height: HEIGHT - SPACE.top - SPACE.bottom,
    range: heldRange ?? rangeDb(points, profile.filters),
  })
  const columns = $derived(FREQ_TICKS.map((freq) => ({ freq, x: freqToX(freq, plot.width) })))
  const rows = $derived(dbTicks(plot.range).map((db) => ({ db, y: dbToY(db, plot) })))
  const handles = $derived(
    profile.filters
      .map((filter, index) => ({ index, enabled: filter.enabled, ...filterPoint(filter, plot) }))
      // The last one is on top.
      .sort((a, b) => Number(a.index === selected) - Number(b.index === selected)),
  )

  function edit(index: number, values: Partial<EqFilter>): void {
    previewProfile(profileId, (old) => changeFilter(old, index, values))
  }

  /** In the drawing, so that scrolling the page does not matter. */
  function position(event: PointerEvent): { x: number; y: number } {
    const box = svg.getBoundingClientRect()
    return { x: event.clientX - box.left, y: event.clientY - box.top }
  }

  function grab(event: PointerEvent, index: number): void {
    if (event.button !== 0 || !event.isPrimary || drag) return
    finish()
    // Saves a number that is still being typed, before the filter is read.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur()
    onselect(index)
    heldRange = plot.range
    const filter = profile.filters[index]
    drag = { pointerId: event.pointerId, index, filter, ...position(event), next: null, frame: 0 }
    // Not on the point: it moves in the document when it becomes the last one.
    svg.setPointerCapture(event.pointerId)
  }

  function follow(event: PointerEvent): void {
    if (!drag || event.pointerId !== drag.pointerId) return
    drag.next = position(event)
    drag.frame ||= requestAnimationFrame(move)
  }

  function move(): void {
    if (!drag) return
    cancelAnimationFrame(drag.frame)
    drag.frame = 0
    if (!drag.next) return
    const { index, filter, x, y, next } = drag
    drag.next = null
    edit(index, dragFilter(filter, next.x - x, next.y - y, plot))
  }

  function release(event: PointerEvent): void {
    if (event.pointerId !== drag?.pointerId) return
    follow(event)
    finish()
  }

  /** The pointer is gone without a release, or the drag has ended already. */
  function lose(event: PointerEvent): void {
    if (event.pointerId === drag?.pointerId) finish()
  }

  /** Ends a drag or a turn of the wheel, and saves it. */
  function finish(): void {
    move()
    if (drag && svg?.hasPointerCapture(drag.pointerId)) svg.releasePointerCapture(drag.pointerId)
    clearTimeout(turn?.timer)
    drag = null
    turn = null
    heldRange = null
    endPreview()
  }

  function onkeydown(event: KeyboardEvent): void {
    if (!drag || event.key !== 'Escape') return
    event.preventDefault()
    const { index, filter } = drag
    cancelAnimationFrame(drag.frame)
    drag.frame = 0
    drag.next = null
    edit(index, filter)
    finish()
  }

  function onwheel(event: WheelEvent, index: number): void {
    event.preventDefault()
    if (drag && drag.index !== index) return
    // Unlike `deltaY` it does not depend on the scroll settings of Windows: 120 per notch.
    const notches = (event as WheelEvent & { wheelDeltaY: number }).wheelDeltaY / 120
    if (!notches) return
    const { q } = profile.filters[index]
    clearTimeout(turn?.timer)
    // Another point, or Q was changed elsewhere.
    if (turn?.index !== index || turn.q !== q) {
      if (!drag) finish()
      turn = { index, exact: q, q, timer: 0 }
    }
    onselect(index)
    heldRange ??= plot.range
    turn.exact = turnQ(turn.exact, notches)
    turn.q = roundQ(turn.exact)
    edit(index, { q: turn.q })
    // During a drag the release is the end.
    if (!drag) turn.timer = window.setTimeout(finish, WHEEL_END_MS)
  }

  // Leaving the tab, or another profile. Later, because until this is removed the selected
  // profile is still the old one.
  onDestroy(() => queueMicrotask(finish))
</script>

<svelte:window onkeydowncapture={onkeydown} />

<div class="curve" bind:clientWidth={width}>
  <svg
    {width}
    height={HEIGHT}
    role="img"
    aria-label={`Response curve of ${profile.name}, 20 Hz to 20 kHz${bypass ? ', bypassed' : ''}`}
    class={{ dragging: drag }}
    bind:this={svg}
    onpointermove={follow}
    onpointerup={release}
    onpointercancel={lose}
    onlostpointercapture={lose}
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
      {#each handles as { index, enabled, x, y } (index)}
        <g
          role="presentation"
          class={['point', { selected: index === selected, off: !enabled }]}
          transform={`translate(${x} ${y})`}
          onpointerdown={(event) => grab(event, index)}
          onwheel={(event) => onwheel(event, index)}
        >
          <circle class="hit" r="20" />
          <circle class="dot" r="11" />
          <text dy="0.35em" text-anchor="middle">{index + 1}</text>
        </g>
      {/each}
    </g>
  </svg>
</div>

<style>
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

  .point {
    cursor: grab;
  }

  .dragging,
  .dragging .point {
    cursor: grabbing;
  }

  .hit {
    fill: transparent;
  }

  .dot {
    fill: var(--raised);
    stroke: var(--fg-secondary);
    stroke-width: 1.5;
  }

  .point text {
    fill: var(--fg);
    font-weight: 600;
  }

  .point.off .dot {
    stroke: var(--line-strong);
  }

  .point.off text {
    fill: var(--fg-dim);
  }

  .point.selected .dot {
    fill: var(--accent);
    stroke: var(--accent);
  }

  .point.selected text {
    fill: var(--bg);
  }

  .point.selected.off .dot {
    fill-opacity: 0.6;
    stroke-opacity: 0.6;
  }
</style>
