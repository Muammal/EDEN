<script lang="ts">
  import { eden, invoke } from "./eden.svelte";

  type Repeat = "never" | "daily" | "weekdays" | "weekly";
  type Reminder = { id: number; text: string; due: number | null; rang: number | null; repeat: Repeat };

  let all = $state<Reminder[] | null>(null);
  let text = $state("");
  let at = $state(soon());
  let repeat = $state<Repeat>("never");
  let error = $state("");

  const coming = $derived(all?.filter((r) => r.due !== null) ?? []);
  const over = $derived(all?.filter((r) => r.due === null) ?? []);

  /** The next full hour that is at least 15 minutes away, as the date field wants it. */
  function soon() {
    const d = new Date(Date.now() + 75 * 60_000);
    d.setMinutes(0);
    const two = (n: number) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}T${two(d.getHours())}:00`;
  }

  async function load() {
    all = await invoke<Reminder[]>("reminders");
  }
  $effect(() => {
    void eden.noted;
    load();
  });

  async function add(event: SubmitEvent) {
    event.preventDefault();
    error = "";
    try {
      await invoke("add_reminder", { text, at, repeat });
      text = "";
      repeat = "never";
    } catch (why) {
      error = `Not set: ${why}.`;
    }
    load();
  }

  async function remove(id: number) {
    await invoke("remove_reminder", { id });
    load();
  }

  function when(seconds: number) {
    const d = new Date(seconds * 1000);
    const days = Math.round((new Date(d).setHours(0, 0, 0, 0) - new Date().setHours(0, 0, 0, 0)) / 86_400_000);
    const time = d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
    const names: Record<number, string> = { "-1": "Yesterday", 0: "Today", 1: "Tomorrow" };
    const year = d.getFullYear() === new Date().getFullYear() ? undefined : "numeric";
    return `${names[days] ?? d.toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", year })}, ${time}`;
  }

  const repeats: Record<Repeat, string> = { never: "Once", daily: "Every day", weekdays: "Monday to Friday", weekly: "Every week" };
</script>

<div class="list">
  <header><h1>Reminders</h1></header>
  <p>Eden says them aloud and shows a notification. If the computer was off or asleep, they come as soon as it is back.</p>
  <form onsubmit={add}>
    <input type="text" bind:value={text} maxlength="300" placeholder="Call the dentist" aria-label="What to remind you of" />
    <input type="datetime-local" bind:value={at} required aria-label="When" />
    <select bind:value={repeat} aria-label="How often">
      {#each Object.entries(repeats) as [value, name]}<option {value}>{name}</option>{/each}
    </select>
    <button class="gold" disabled={!text.trim()}>Set reminder</button>
  </form>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if all && !all.length}
    <p class="none">Nothing is set. Add a reminder here, or say “remind me to stretch in 20 minutes”.</p>
  {/if}
  {#snippet rows(list: Reminder[], done: boolean)}
    <ul>
      {#each list as r (r.id)}
        <li class={{ done }}>
          <time>{when((r.due ?? r.rang)!)}</time>
          <span class="what">{r.text}{#if r.repeat !== "never"}<small>{repeats[r.repeat]}</small>{/if}</span>
          <button class="link" onclick={() => remove(r.id)} aria-label={`${done ? "Remove" : "Cancel"} “${r.text}”`}>{done ? "Remove" : "Cancel"}</button>
        </li>
      {/each}
    </ul>
  {/snippet}
  {#if coming.length}<h2>Coming up</h2>{@render rows(coming, false)}{/if}
  {#if over.length}<h2>Went off in the last 7 days</h2>{@render rows(over, true)}{/if}
</div>

<style>
  time { width: 150px; }
  small { display: block; color: var(--soft); font-size: 13px; }
  .done .what { color: var(--soft); }
  .none { margin-top: 20px; }
</style>
