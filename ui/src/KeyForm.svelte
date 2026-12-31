<script lang="ts">
  import { invoke } from "./eden.svelte";

  let { id, name, about, free = true, saved, changed }: { id: string; name: string; about: string; free?: boolean; saved: boolean; changed: () => void } = $props();
  let value = $state("");
  let busy = $state(false);
  let note = $state("");
  let bad = $state(false);

  async function run(action: () => Promise<string>) {
    busy = true;
    note = "";
    try {
      note = await action();
      bad = false;
    } catch (error) {
      note = String(error);
      bad = true;
    }
    busy = false;
    changed();
  }

  const save = () =>
    run(async () => {
      const told = await invoke<string>("save_key", { id, key: value });
      value = "";
      return told;
    });

  const remove = () =>
    run(async () => {
      await invoke("remove_key", { id });
      return "Key removed.";
    });
</script>

<form onsubmit={(e) => { e.preventDefault(); save(); }}>
  <header>
    <label for={id}>{name}</label>
    {#if saved}<span class="saved">Saved</span>{/if}
    <button type="button" class="link" onclick={() => invoke("open_key_page", { id })}>{free ? "Get a free key" : "Get a key"}</button>
  </header>
  <p>{about}</p>
  <div class="row">
    <input {id} type="password" autocomplete="off" spellcheck="false" bind:value placeholder={saved ? "Paste a new key to replace the saved one" : "Paste the key"} />
    <button class="gold" disabled={!value.trim() || busy}>{busy ? "Checking…" : "Save"}</button>
  </div>
  <div class="state" role="status">
    {#if note}<span class={bad ? "error" : "told"}>{note}</span>{/if}
    {#if saved}<button type="button" class="link" disabled={busy} onclick={remove}>Remove key</button>{/if}
  </div>
</form>

<style>
  header { display: flex; align-items: center; gap: 12px; }
  label { font-size: 20px; font-weight: var(--eden-weight-label); }
  .saved { background: var(--picked); color: var(--on-picked); font-weight: var(--eden-weight-label); border-radius: var(--eden-radius-pill); padding: 1px 14px; }
  header .link { margin-left: auto; }
  .row { display: flex; gap: 10px; margin-top: 14px; }
  input { flex: 1; }
  .state { display: flex; justify-content: space-between; gap: 16px; align-items: flex-start; margin-top: 12px; }
  .state:not(:has(*)) { display: none; }
</style>
