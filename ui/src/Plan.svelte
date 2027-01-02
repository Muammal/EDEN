<script lang="ts">
  // The steps of a larger job. Those that are done have a tick.
  import Icon from "./Icon.svelte";
  import { CHECK } from "./icons";
  let { steps, done = 0, running = false }: { steps: string[]; done?: number; running?: boolean } = $props();
</script>

<ol>
  {#each steps as step, i (i)}
    <li class={{ done: i < done, now: running && i === done }} aria-current={running && i === done ? "step" : undefined}>
      <span class="mark">{#if i < done}<Icon path={CHECK} />{:else}{i + 1}{/if}</span>
      <span dir="auto">{step}</span>{#if i < done}<span class="unseen">, done</span>{/if}
    </li>
  {/each}
</ol>

<style>
  ol { list-style: none; padding: 0; display: grid; gap: 8px; }
  li { display: grid; grid-template-columns: 26px minmax(0, 1fr); gap: 12px; align-items: start; line-height: 26px; overflow-wrap: anywhere; }
  .mark { display: grid; place-items: center; width: 26px; height: 26px; border-radius: 50%; border: 2px solid var(--eden-muted); font-size: 14px; line-height: 1; font-variant-numeric: lining-nums; font-weight: var(--eden-weight-label); }
  .done .mark, .now .mark { border-color: var(--eden-color-gold); background: var(--eden-color-gold); color: var(--eden-color-night); }
  .now { font-weight: var(--eden-weight-label); }
  .mark :global(svg) { width: 17px; height: 17px; stroke-width: 3; }
  .unseen { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
</style>
