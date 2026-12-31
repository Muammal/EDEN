<script lang="ts">
  import { eden } from "./eden.svelte";
  import Offline from "./Offline.svelte";
</script>

<div class="page">
  <header><h1>Local models</h1></header>
  <Offline />
  <button class="gold back" onclick={() => (eden.view = "chat")}>Back to chat</button>
</div>

<style>
  .back { margin-top: 24px; }
</style>
