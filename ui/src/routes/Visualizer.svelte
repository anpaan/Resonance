<script lang="ts">
  import Spectrum from '../lib/Spectrum.svelte'
</script>

<div class="view">
  <h1>Visualizer</h1>
  <div class="spectrum">
    <Spectrum />
  </div>
</div>

<style>
  .view {
    height: 100%;
    display: flex;
    flex-direction: column;
  }

  .spectrum {
    flex: 1;
    min-height: 0;
  }
</style>
