<script lang="ts">
  import { onMount } from "svelte";
  import { invoke, openChat, workIn } from "./eden.svelte";

  let folders = $state<[string, string][] | null>(null);
  let error = $state("");
  let busy = $state(false);

  async function load() {
    folders = await invoke<[string, string][]>("folders");
  }
  onMount(load);

  async function act(command: string, args = {}) {
    error = "";
    busy = true;
    try {
      await invoke(command, args);
    } catch (why) {
      error = `That did not work: ${why}.`;
    }
    busy = false;
    load();
  }
</script>

<div class="page">
  <header><h1>Work folders</h1></header>
  <p>These are folders on this computer. Add one, and Eden can read, search and change the files in it. Before a change, Eden shows it to you and asks, and it keeps the old version. What Eden reads goes to your language model.</p>
  <button class="gold add" disabled={busy} onclick={() => act("add_folder")}>Add a folder</button>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if folders?.length}
    <ul>
      {#each folders as [name, path] (name)}
        <li>
          <span class="what"><strong>{name}</strong><span class="path">{path}</span></span>
          <button class="link" onclick={() => { openChat(null); workIn(name); }} aria-label={`Start a chat that works in “${name}”`}>Chat in it</button>
          <button class="link" disabled={busy} onclick={() => act("remove_folder", { name })} aria-label={`Take “${name}” off the list`}>Take off the list</button>
        </li>
      {/each}
    </ul>
    <p class="hint">Eden can work in all of them. To keep a chat to one folder, choose “Chat in it”, or the button “Folder” under the message box. Then ask, for example: “What is in here?”</p>
  {:else if folders}
    <p class="hint">No folders yet. Eden can still find files by name and open them, but not read them.</p>
  {/if}
</div>

<style>
  .add { margin: 20px 0 4px; }
  .error { margin-top: 16px; }
  ul { margin-top: 20px; }
  .path { display: block; color: var(--eden-muted); overflow-wrap: anywhere; }
  .hint { margin-top: 20px; }
</style>
