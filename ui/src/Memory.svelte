<script lang="ts">
  import { eden, invoke } from "./eden.svelte";

  type Memory = { id: number; text: string; at: number };

  let memories = $state<Memory[] | null>(null);
  let text = $state("");
  let error = $state("");
  let sure = $state<number | null>(null);

  async function load() {
    memories = await invoke<Memory[]>("memories");
  }
  $effect(() => {
    void eden.noted;
    load();
  });

  async function add(event: SubmitEvent) {
    event.preventDefault();
    error = "";
    try {
      await invoke("add_memory", { text });
      text = "";
    } catch (why) {
      error = `Not saved: ${why}.`;
    }
    load();
  }

  async function forget(id: number) {
    if (sure !== id) {
      sure = id;
      return;
    }
    sure = null;
    await invoke("forget_memory", { id });
    load();
  }

  const day = (m: Memory) => new Date(m.at * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short" });
</script>

<div class="list">
  <header><h1>Memory</h1></header>
  <p>What you asked Eden to remember. The list stays on this computer, and Eden sends it to your language model with every request, so keep passwords out of it.</p>
  <form onsubmit={add}>
    <input type="text" bind:value={text} maxlength="300" placeholder="I’m allergic to nuts" aria-label="Something to remember" />
    <button class="gold" disabled={!text.trim()}>Remember</button>
  </form>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if memories?.length}
    <ul>
      {#each memories as m (m.id)}
        <li>
          <time>{day(m)}</time>
          <span class="what">{m.text}</span>
          <button class="link" onclick={() => forget(m.id)} onblur={() => (sure = null)} aria-label={`Forget “${m.text}”`}>{sure === m.id ? "Really forget it?" : "Forget"}</button>
        </li>
      {/each}
    </ul>
  {:else if memories}
    <p class="none">Nothing yet. Add something here, or say “remember that my sister is called Ada”.</p>
  {/if}
</div>

<style>
  ul { margin-top: 20px; }
  .none { margin-top: 20px; }
</style>
