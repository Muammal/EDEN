<script lang="ts">
  import { onMount } from "svelte";
  import { eden, invoke, type Deed } from "./eden.svelte";

  let deeds = $state<Deed[] | null>(null);
  let sure = $state(false);

  async function load() {
    deeds = await invoke<Deed[]>("deeds");
  }
  onMount(load);

  // Keeps up while Eden is working.
  $effect(() => {
    void [eden.step, eden.answer === null];
    load();
  });

  const days = $derived.by(() => {
    const found: { name: string; deeds: Deed[] }[] = [];
    for (const deed of deeds ?? []) {
      const name = new Date(deed.at * 1000).toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" });
      if (found.at(-1)?.name !== name) found.push({ name, deeds: [] });
      found.at(-1)!.deeds.push(deed);
    }
    return found;
  });

  const time = (deed: Deed) => new Date(deed.at * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

  async function forget() {
    if (!sure) {
      sure = true;
      return;
    }
    sure = false;
    await invoke("forget_deeds");
    load();
  }
</script>

<div class="page">
  <header>
    <h1>Activity</h1>
    {#if deeds?.length}
      <button class="link" onclick={forget} onblur={() => (sure = false)}>{sure ? "Really clear it?" : "Clear"}</button>
    {/if}
  </header>
  <p>Everything Eden did on this computer, and what you didn’t allow. The list stays on this computer.</p>
  {#each days as day (day.name)}
    <h2>{day.name}</h2>
    <ul>
      {#each day.deeds as deed}
        <li>
          <time>{time(deed)}</time>
          <span class="what">{deed.what}</span>
          <span class={["outcome", { off: !["done", "allowed"].includes(deed.outcome) }]}>{deed.outcome}</span>
        </li>
      {/each}
    </ul>
  {:else}
    {#if deeds}<p class="none">Nothing yet. Try “open Notepad” or “turn the volume down”.</p>{/if}
  {/each}
</div>

<style>
  .none { margin-top: 28px; }
  .outcome { color: var(--eden-muted); text-align: right; max-width: 45%; }
  /* What did not happen stands out. */
  .outcome.off { color: var(--eden-text); font-weight: var(--eden-weight-label); }
</style>
