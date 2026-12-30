<script lang="ts">
  import { onMount } from "svelte";
  import { eden, invoke, loadChats } from "./eden.svelte";

  type Count = { chats: number; memories: number; reminders: number; skipped: number };

  let about = $state<{ version: string; folder: string } | null>(null);
  let busy = $state(false);
  let note = $state("");
  let bad = $state(false);

  onMount(async () => (about = await invoke("about")));

  const many = (n: number, one: string, more: string) => `${n} ${n === 1 ? one : more}`;
  const list = (c: Count) => `${many(c.chats, "chat", "chats")}, ${many(c.memories, "memory", "memories")} and ${many(c.reminders, "reminder", "reminders")}`;

  async function run(command: string, tell: (count: Count, path: string) => string) {
    busy = true;
    note = "";
    try {
      const done = await invoke<{ count: Count; path: string } | null>(command);
      note = done ? tell(done.count, done.path) : "";
      bad = false;
    } catch (why) {
      note = `That did not work: ${why}.`;
      bad = true;
    }
    busy = false;
    loadChats();
  }

  const save = () => run("save_backup", (c, path) => `Saved ${list(c)} in ${path}.`);
  const restore = () =>
    run("restore_backup", (c) => `Added ${list(c)}.${c.skipped ? ` Skipped ${c.skipped} that were already here, are over, or did not fit.` : ""}`);
</script>

<div class="list">
  <header><h1>Backup and about</h1></header>
  <h2>Backup</h2>
  <p>One file with your chats, memory and upcoming reminders. It is not encrypted, so keep it somewhere private: a folder in OneDrive is also copied to the cloud. API keys and settings are not in it.</p>
  <div class="row">
    <button class="gold" disabled={busy} onclick={save}>Save a backup</button>
    <button class="plain" disabled={busy} onclick={restore}>Restore from a file</button>
  </div>
  <p class="small">Restoring adds what is missing. It never replaces or deletes anything.</p>
  {#if note}<p class={["note", { bad }]} role="status">{note}</p>{/if}
  <h2>About</h2>
  <p>Eden {about?.version}. Its settings, chats and speech models are in {about?.folder}.</p>
  <div class="row">
    <button class="link" onclick={() => invoke("open_data_folder")}>Open that folder</button>
    <button class="link" onclick={() => (eden.view = "welcome")}>Show the welcome screen again</button>
  </div>
</div>

<style>
  .row { display: flex; flex-wrap: wrap; gap: 10px 16px; margin: 14px 0 10px; }
  .plain { border: 1px solid var(--line); border-radius: 9px; padding: 8px 16px; }
  .plain:hover:not(:disabled) { background: var(--hover); }
  .small { font-size: 13px; }
  .note { color: var(--good); margin-top: 10px; overflow-wrap: anywhere; }
  .note.bad { color: var(--bad); }
  h2 { margin-top: 30px; }
</style>
