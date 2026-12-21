<script lang="ts">
  import { appInfo } from './lib/api'

  const info = appInfo()
</script>

<main>
  {#await info then { name, version }}
    <h1>{name}</h1>
    <p>Version {version}</p>
  {:catch error}
    <p role="alert">Could not reach the app core: {String(error)}</p>
  {/await}
</main>

<style>
  main {
    min-height: 100vh;
    display: grid;
    place-content: center;
    text-align: center;
  }
</style>
