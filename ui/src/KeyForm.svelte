<script lang="ts">
  import { invoke } from "./eden.svelte";

  let { id, name, about, saved, changed }: { id: string; name: string; about: string; saved: boolean; changed: () => void } = $props();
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
    <button type="button" class="link" onclick={() => invoke("open_key_page", { id })}>Get a free key</button>
  </header>
  <p>{about}</p>
  <div class="row">
    <input {id} type="password" autocomplete="off" spellcheck="false" bind:value placeholder={saved ? "Paste a new key to replace the saved one" : "Paste the key"} />
    <button class="gold" disabled={!value.trim() || busy}>{busy ? "Checking…" : "Save"}</button>
  </div>
  <div class="state" role="status">
    {#if note}<span class={bad ? "bad" : "good"}>{note}</span>{/if}
    {#if saved}<button type="button" class="link" disabled={busy} onclick={remove}>Remove key</button>{/if}
  </div>
</form>

<style>
  p { color: var(--soft); max-width: 62ch; }
  header { display: flex; align-items: center; gap: 10px; }
  label { font: 500 19px/1.3 var(--serif); }
  .saved { background: var(--mine); color: var(--gold-text); font-size: 12.5px; font-weight: 600; border-radius: 99px; padding: 2px 10px; }
  header .link { margin-left: auto; }
  .row { display: flex; gap: 8px; margin-top: 12px; }
  input { flex: 1; min-width: 0; background: var(--card); border: 1px solid var(--line); border-radius: 9px; padding: 8px 12px; }
  input::placeholder { color: var(--soft); }
  .state { display: flex; gap: 14px; align-items: center; margin-top: 8px; font-size: 13.5px; }
  .state:not(:has(*)) { display: none; }
  .good { color: var(--good); }
  .bad { color: var(--bad); }
</style>
