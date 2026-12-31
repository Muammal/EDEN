<script lang="ts">
  import { eden, invoke, on } from "./eden.svelte";

  type Repeat = "never" | "daily" | "weekdays" | "weekly" | "monthly" | "yearly";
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
    focus = await invoke<Running | null>("focus");
    now = Date.now();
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

  const repeats: Record<Repeat, string> = { never: "Once", daily: "Every day", weekdays: "Monday to Friday", weekly: "Every week", monthly: "Every month", yearly: "Every year" };

  type Running = { until: number; next: string };
  let focus = $state<Running | null>(null);
  let plan = $state({ minutes: 25, pause: 5, rounds: 4 });
  let now = $state(Date.now());
  const left = $derived(focus ? Math.max(0, Math.ceil(focus.until - now / 1000)) : 0);
  $effect(() => {
    if (!focus) return;
    const tick = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(tick);
  });

  async function start() {
    error = "";
    try {
      await invoke("start_focus", $state.snapshot(plan));
    } catch (why) {
      error = `Not started: ${why}.`;
    }
    load();
  }

  async function stop() {
    await invoke("stop_focus");
    load();
  }
</script>

<div class="page">
  <header><h1>Reminders</h1></header>
  <p>Eden says them aloud and shows a notification. If the computer was off or asleep, they come as soon as it is back.{on("calendar") ? " Appointments in your calendar remind you by themselves." : ""}</p>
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
  {#if on("focus")}
    <section class="focus">
      <h2>Focus timer</h2>
      {#if focus}
        <p class="clock" role="timer">{Math.floor(left / 60)}:{String(left % 60).padStart(2, "0")}</p>
        <p>Then: {focus.next}</p>
        <button class="plain" onclick={stop}>Stop the timer</button>
      {:else}
        <form onsubmit={(e) => { e.preventDefault(); start(); }}>
          <label>Minutes of work<input type="number" min="1" max="180" required bind:value={plan.minutes} /></label>
          <label>Minutes of break<input type="number" min="1" max="60" required bind:value={plan.pause} /></label>
          <label>Rounds<input type="number" min="1" max="12" required bind:value={plan.rounds} /></label>
          <button class="gold">Start</button>
        </form>
      {/if}
    </section>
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
  time { width: 190px; }
  .focus { margin-top: 26px; padding: 18px 24px 22px; border-radius: 24px; background: var(--eden-surface); }
  .focus h2 { margin: 0 0 8px; }
  .focus form { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 12px 16px; }
  .focus label { display: grid; gap: 4px; }
  .focus input { width: 130px; background: var(--eden-bg); }
  .focus .plain { margin-top: 14px; background: var(--eden-bg); }
  .clock { font-size: 52px; font-weight: var(--eden-weight-title); line-height: 1.15; font-variant-numeric: tabular-nums; }
  small { display: block; color: var(--eden-muted); font-size: 16px; }
  .none { margin-top: 24px; }
</style>
