<script lang="ts">
  // How many of the free requests are left today.
  import { eden, invoke } from "./eden.svelte";

  type Used = { name: string; used: number; limit: number | null; left: number | null };
  let all = $state<Used[]>([]);

  const load = async () => (all = await invoke<Used[]>("usage"));
  $effect(() => {
    void eden.models;
    load();
  });
  const names: Record<string, string> = { Groq: "Groq, first model", "Groq's second model": "Groq, second model" };
</script>

<svelte:window onfocus={load} />

{#if all.length}
  <h2>Free requests left</h2>
  <p>Every answer takes one or two, deep research several. When one model has none left, the next one takes over.</p>
  <ul>
    {#each all as one (one.name)}
      <li>
        <span class="what">
          <strong>{names[one.name] ?? one.name}</strong>
          {#if one.limit !== null && one.left !== null}
            <meter min="0" max={one.limit} value={one.left} aria-label="Left"></meter>
          {/if}
        </span>
        <span class="count">
          {#if one.limit !== null && one.left !== null}<strong>{one.left}</strong> of {one.limit} left{:else}{one.used} used today{/if}
        </span>
      </li>
    {/each}
  </ul>
{/if}

<style>
  ul { margin: 12px 0 28px; }
  .count { flex: none; min-width: 130px; text-align: end; font-variant-numeric: tabular-nums; }
  meter { display: block; appearance: none; width: 100%; height: 10px; margin-top: 8px; border: 0; background: none; }
  meter::-webkit-meter-inner-element { display: block; }
  meter::-webkit-meter-bar { height: 10px; border: 0; border-radius: 5px; background: var(--eden-surface); }
  meter::-webkit-meter-optimum-value { border-radius: 5px; background: var(--eden-accent); }
</style>
