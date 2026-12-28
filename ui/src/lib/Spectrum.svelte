<!--
  The live spectrum, as large as its container. Captures only while it is on the page; Rust pauses
  it while the window is minimised.
-->
<script lang="ts">
  import { onMount } from 'svelte'
  import { spectrumSubscribe, spectrumUnsubscribe, type SpectrumFrame } from './api'
  import { dbTickLabel, FREQ_TICKS, freqTickLabel, freqToX } from './eq-curve'
  import { bandAt, bandText, DB_TICKS, edgeToX, levelToY, tooltipPlace } from './spectrum'

  /** Room for the labels around the plot. Multiples of 4 are whole pixels at 125 % scaling. */
  const SPACE = { left: 52, right: 20, top: 12, bottom: 28 }
  const CAP_HEIGHT = 2

  let width = $state(0)
  let height = $state(0)
  let canvas: HTMLCanvasElement
  let context: CanvasRenderingContext2D | null = null

  let frame: SpectrumFrame | null = null
  /** `frame` is not on the canvas yet. */
  let fresh = false
  /** Set until the next display frame after a drawing. */
  let waiting: number | null = null

  let pointer = $state.raw<{ x: number; y: number } | null>(null)
  let tipText = $state('')
  let tipWidth = $state(0)
  let tipHeight = $state(0)

  const plot = $derived({
    width: Math.max(width - SPACE.left - SPACE.right, 0),
    height: Math.max(height - SPACE.top - SPACE.bottom, 0),
  })
  const columns = $derived(FREQ_TICKS.map((freq) => ({ freq, x: freqToX(freq, plot.width) })))
  const rows = $derived(DB_TICKS.map((db) => ({ db, y: levelToY(db * 10, plot.height) })))
  const tip = $derived(
    pointer && tooltipPlace(pointer, { width: tipWidth, height: tipHeight }, plot),
  )

  onMount(() => {
    context = canvas.getContext('2d')

    let gone = false
    const subscribed = spectrumSubscribe((next) => {
      if (!gone) show(next)
    })
    subscribed.catch((error) => console.error('no spectrum:', error))

    const observer = new ResizeObserver(([entry]) => {
      const { inlineSize, blockSize } = entry.devicePixelContentBoxSize[0]
      // This also clears the canvas.
      canvas.width = inlineSize
      canvas.height = blockSize
      draw()
    })
    observer.observe(canvas, { box: 'device-pixel-content-box' })

    return () => {
      gone = true
      observer.disconnect()
      if (waiting !== null) cancelAnimationFrame(waiting)
      subscribed.then(spectrumUnsubscribe).catch(() => {})
    }
  })

  /** Draws at once, which is sooner than the next display frame, but only once in each. */
  function show(next: SpectrumFrame): void {
    frame = next
    fresh = true
    if (waiting === null) drawAndWait()
  }

  function drawAndWait(): void {
    draw()
    waiting = requestAnimationFrame(() => {
      waiting = null
      if (fresh) drawAndWait()
    })
  }

  function draw(): void {
    if (!frame || !context) return
    const { bands, peaks, sent_ms } = frame
    const { width: right, height: bottom } = canvas
    const scale = plot.height > 0 ? bottom / plot.height : 1
    const cap = Math.max(Math.round(CAP_HEIGHT * scale), 1)
    const gap = Math.max(Math.round((right / bands.length) * 0.2), 1)

    context.clearRect(0, 0, right, bottom)
    // Read each time, because the accent fades to a new one.
    context.fillStyle = getComputedStyle(canvas).color
    for (let i = 0; i < bands.length; i++) {
      const x = Math.round(edgeToX(i, bands.length, right))
      const barWidth = Math.round(edgeToX(i + 1, bands.length, right)) - x - gap
      // At the floor a line stays.
      const y = Math.min(Math.round(levelToY(bands[i], bottom)), bottom - cap)
      context.fillRect(x, y, barWidth, bottom - y)
      if (i < peaks.length) {
        const peakY = Math.min(Math.round(levelToY(peaks[i], bottom)), bottom - cap)
        context.fillRect(x, peakY, barWidth, cap)
      }
    }
    fresh = false
    updateTip()
    if (sent_ms !== undefined) {
      window.dispatchEvent(new CustomEvent('spectrum-drawn', { detail: sent_ms }))
    }
  }

  function updateTip(): void {
    if (!pointer || !frame) return
    tipText = bandText(bandAt(pointer.x, frame.bands.length, plot.width), frame.bands)
  }

  function onpointermove(event: PointerEvent): void {
    pointer = { x: event.offsetX, y: event.offsetY }
    updateTip()
  }
</script>

<div class="spectrum" bind:clientWidth={width} bind:clientHeight={height}>
  <svg {width} {height} role="img" aria-label="Live spectrum, 20 Hz to 20 kHz">
    <g transform={`translate(${SPACE.left} ${SPACE.top})`}>
      {#each columns as { freq, x } (freq)}
        <line x1={x} x2={x} y1="0" y2={plot.height} />
        <text {x} y={plot.height + 18} text-anchor="middle">{freqTickLabel(freq)}</text>
      {/each}
      <text x="0" y={plot.height + 18}>Hz</text>
      {#each rows as { db, y } (db)}
        <line x1="0" x2={plot.width} y1={y} y2={y} />
        <text x="-8" {y} dy="0.35em" text-anchor="end">
          {dbTickLabel(db)}{db === 0 ? ' dB' : ''}
        </text>
      {/each}
    </g>
  </svg>
  <div
    class="plot"
    style:left="{SPACE.left}px"
    style:top="{SPACE.top}px"
    style:width="{plot.width}px"
    style:height="{plot.height}px"
  >
    <canvas bind:this={canvas} {onpointermove} onpointerleave={() => (pointer = null)}></canvas>
    {#if tip && tipText}
      <div
        class="tip"
        style:left="{tip.left}px"
        style:top="{tip.top}px"
        bind:offsetWidth={tipWidth}
        bind:offsetHeight={tipHeight}
      >
        {tipText}
      </div>
    {/if}
  </div>
</div>

<style>
  .spectrum {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  svg {
    display: block;
  }

  .plot {
    position: absolute;
  }

  canvas {
    display: block;
    width: 100%;
    height: 100%;
    /* What the bars and caps are drawn with. */
    color: var(--accent);
  }

  line {
    stroke: var(--line);
    shape-rendering: crispEdges;
  }

  text {
    fill: var(--fg-muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .tip {
    position: absolute;
    padding: 4px 10px;
    border: 1px solid var(--line-strong);
    border-radius: 6px;
    background: var(--raised);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    line-height: 18px;
    white-space: nowrap;
    pointer-events: none;
  }
</style>
