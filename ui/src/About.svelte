<script lang="ts">
  import { onMount } from "svelte";
  import { eden, invoke, loadChats, type Choices } from "./eden.svelte";

  type Count = { chats: number; memories: number; reminders: number; skills: number; events: number; notes: number; skipped: number };

  let about = $state<{ version: string; folder: string } | null>(null);
  let busy = $state(false);
  let note = $state("");
  let bad = $state(false);

  type News = { version: string | null; newer: boolean };
  let news = $state<News | null>(null);
  let looking = $state(false);
  let failed = $state("");

  onMount(async () => {
    about = await invoke("about");
    news = await invoke<News | null>("news", { look: false });
  });

  async function look() {
    [looking, failed] = [true, ""];
    try {
      news = await invoke<News>("news", { look: true });
    } catch (why) {
      failed = `Could not look: ${why}.`;
    }
    looking = false;
  }

  async function daily(check_updates: boolean) {
    if (!eden.choices) return;
    const choices = { ...$state.snapshot(eden.choices), check_updates };
    eden.choices = await invoke<Choices>("choose", { choices });
  }

  const many = (n: number, one: string, more: string) => `${n} ${n === 1 ? one : more}`;
  const list = (c: Count) => `${many(c.chats, "chat", "chats")}, ${many(c.memories, "memory", "memories")}, ${many(c.reminders, "reminder", "reminders")}, ${many(c.events, "event", "events")}, ${many(c.notes, "note", "notes")} and ${many(c.skills, "skill", "skills")}`;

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

<div class="page">
  <header><h1>Backup and about</h1></header>
  <h2>Backup</h2>
  <p>One file with your chats, memory, upcoming reminders, your own calendar, notes and the skills you wrote. It is not encrypted, so keep it somewhere private: a folder in OneDrive is also copied to the cloud. API keys, settings and your list of folders are not in it.</p>
  <div class="row">
    <button class="gold" disabled={busy} onclick={save}>Save a backup</button>
    <button class="plain" disabled={busy} onclick={restore}>Restore from a file</button>
  </div>
  <p>Restoring adds what is missing. It never replaces or deletes anything.</p>
  {#if note}<p class={bad ? "error" : "told"} role="status">{note}</p>{/if}
  <h2 class="next">New versions</h2>
  <p>Once a day, Eden can look on GitHub whether there is a newer version, and tell you. It never installs one by itself.</p>
  <div class="row">
    {#if eden.choices}
      <label class="switch"><input type="checkbox" role="switch" checked={eden.choices.check_updates} onchange={(e) => daily(e.currentTarget.checked)} aria-label="Look for new versions every day" /><span>{eden.choices.check_updates ? "On" : "Off"}</span></label>
    {/if}
    <button class="plain" disabled={looking} onclick={look}>{looking ? "Looking…" : "Look now"}</button>
    {#if news?.newer}<button class="gold" onclick={() => invoke("open_update")}>Get Eden {news.version}</button>{/if}
  </div>
  {#if failed}<p class="error" role="alert">{failed}</p>
  {:else if news}<p class="told" role="status">{news.newer ? `Eden ${news.version} is there. You have ${about?.version}. Install it over this one: your chats and settings stay.` : news.version ? "You have the newest version." : "No version has been published on GitHub yet, so there is nothing newer."}</p>{/if}
  <h2 class="next">About</h2>
  <p>Eden {about?.version}. Its settings, chats and speech models are in {about?.folder}.</p>
  <div class="row">
    <button class="link" onclick={() => invoke("open_data_folder")}>Open that folder</button>
    <button class="link" onclick={() => (eden.view = "welcome")}>Show the welcome screen again</button>
  </div>
</div>

<style>
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 20px; margin: 18px 0 14px; }
  .told, .error { margin-top: 18px; }
  .next { margin-top: 32px; }
</style>
