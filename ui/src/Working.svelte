<script lang="ts">
  // Under an answer that is not finished: what Eden is doing, and since when.
  import { onMount } from "svelte";
  import { eden } from "./eden.svelte";

  let now = $state(Date.now());
  onMount(() => {
    const clock = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(clock);
  });
  const seconds = $derived(Math.max(0, Math.floor((now - eden.since) / 1000)));
  const time = $derived(seconds < 60 ? `${seconds} s` : `${Math.floor(seconds / 60)} min ${seconds % 60} s`);
</script>

<p class="working">
  <span class="dot" aria-hidden="true"></span>
  <span class="what">{eden.step || (eden.answer ? "Answering" : "Thinking")}</span>
  <span class="time" role="timer">{time}</span>
  <span class="stop"><kbd>Esc</kbd> stops</span>
</p>

<style>
  .working { display: flex; align-items: center; gap: 12px; margin: 0 0 22px 12px; color: var(--eden-muted); }
  .dot { flex: none; width: 12px; height: 12px; border-radius: 50%; background: var(--eden-color-gold); animation: beat 900ms ease-in-out infinite alternate; }
  @keyframes beat { from { transform: scale(0.6); } }
  .what { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .time { flex: none; font-variant-numeric: tabular-nums; }
  .stop { flex: none; }
  kbd { padding: 1px 8px; border: 2px solid var(--line); border-radius: 8px; font: var(--eden-weight-label) 14px/1.5 var(--eden-font); }
</style>
