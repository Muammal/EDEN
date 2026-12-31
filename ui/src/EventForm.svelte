<script module lang="ts">
  export type Repeat = "never" | "daily" | "weekdays" | "weekly" | "monthly" | "yearly";
  /** An event of the user's own calendar. Times are "2026-12-31 14:00". */
  export type Entry = { id: number; title: string; place: string; notes: string; start: string; end: string; all_day: boolean; repeat: Repeat; until: string; remind: number | null; skip: string[] };
  export const repeats: Record<Repeat, string> = { never: "Does not repeat", daily: "Every day", weekdays: "Monday to Friday", weekly: "Every week", monthly: "Every month", yearly: "Every year" };
  /** The same as in Eden: no reminder for this event. */
  const NONE = -100_000;
</script>

<script lang="ts">
  // Adds an event to the user's own calendar, or changes one.
  import { dateOf, day, later, timeOf } from "./dates";
  import { eden, invoke, on } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { CROSS } from "./icons";

  let { changed }: { changed: (date: string) => void } = $props();
  let dialog: HTMLDialogElement;
  let e = $state<Entry>(empty(dateOf(new Date())));
  let [date, time, endDate, endTime] = $state(["", "", "", ""]);
  /** The one time of a repeated event that was opened. */
  let once = $state<number | null>(null);
  let error = $state("");
  let sure = $state<"" | "all" | "once">("");
  let busy = $state(false);

  function empty(date: string): Entry {
    return { id: 0, title: "", place: "", notes: "", start: date, end: "", all_day: false, repeat: "never", until: "", remind: null, skip: [] };
  }

  /** For a new event on this day. It starts at the next full hour. */
  export function add(on: string) {
    const next = new Date(Date.now() + 60 * 60_000);
    const hour = on === dateOf(new Date()) && next.getHours() > 0 ? next.getHours() : 9;
    e = empty(on);
    [date, endDate, once] = [on, on, null];
    time = `${String(hour).padStart(2, "0")}:00`;
    endTime = hour === 23 ? "23:59" : `${String(hour + 1).padStart(2, "0")}:00`;
    show();
  }

  export async function change(id: number, start: number) {
    const found = await invoke<Entry | null>("event", { id });
    if (!found) return;
    e = found;
    [date, time] = found.start.split(" ");
    [endDate, endTime] = found.end.split(" ");
    if (found.all_day) [time, endTime] = ["09:00", "10:00"];
    once = found.repeat === "never" ? null : start;
    show();
  }

  function show() {
    [error, sure] = ["", ""];
    dialog.showModal();
  }

  /** What is moved takes as long as before. */
  function move(to: { date?: string; time?: string }) {
    const from = new Date(`${date}T${time}`).getTime();
    const length = new Date(`${endDate}T${endTime}`).getTime() - from;
    if (to.date) date = to.date;
    if (to.time) time = to.time;
    const end = new Date(new Date(`${date}T${time}`).getTime() + Math.max(length, 0));
    if (!Number.isNaN(end.getTime())) [endDate, endTime] = [dateOf(end), timeOf(end)];
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    [busy, error] = [true, ""];
    const entry = { ...$state.snapshot(e), start: e.all_day ? date : `${date} ${time}`, end: e.all_day ? endDate : `${endDate} ${endTime}` };
    try {
      await invoke("save_event", { event: entry });
      dialog.close();
      changed(date);
    } catch (why) {
      error = `Not saved: ${why}.`;
    }
    busy = false;
  }

  async function remove(what: "all" | "once") {
    if (sure !== what) return (sure = what);
    try {
      await invoke("remove_event", { id: e.id, only: what === "once" ? once : null });
      dialog.close();
      changed(once ? dateOf(new Date(once * 1000)) : date);
    } catch (why) {
      error = `Not removed: ${why}.`;
    }
  }

  const span = (minutes: number) => (minutes === 0 ? "When it begins" : minutes % 1440 === 0 ? (minutes === 1440 ? "1 day before" : `${minutes / 1440} days before`) : minutes % 60 === 0 ? (minutes === 60 ? "1 hour before" : `${minutes / 60} hours before`) : `${minutes} minutes before`);
  /** A whole day starts at midnight, so "in the morning" is after that. */
  const times = $derived.by(() => {
    const usual = eden.choices?.event_minutes ?? 10;
    const list: [number | null, string][] = e.all_day
      ? [[null, "No reminder"], [-540, "That day at 9:00"], [900, "The day before at 9:00"], [6 * 1440 + 900, "A week before"]]
      : [[null, usual < 0 ? "As usual: none" : `As usual: ${span(usual).toLowerCase()}`], [NONE, "No reminder"], ...[0, 5, 10, 30, 60, 120, 1440, 10080].map((n): [number, string] => [n, span(n)])];
    if (!list.some(([value]) => value === e.remind)) list.push([e.remind, e.remind === NONE ? "No reminder" : e.remind! < 0 ? "During the day" : span(e.remind!)]);
    return list;
  });
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} aria-label={e.id ? "Change the event" : "New event"} onclick={(event) => event.target === dialog && dialog.close()}>
  <form onsubmit={save}>
    <header><h2>{e.id ? "Change the event" : "New event"}</h2><button type="button" class="icon" aria-label="Close" onclick={() => dialog.close()}><Icon path={CROSS} /></button></header>
    <!-- svelte-ignore a11y_autofocus -->
    <label>Title<input type="text" bind:value={e.title} maxlength="120" required autofocus={!e.id} dir="auto" autocomplete="off" placeholder="Dentist" /></label>
    <label class="switch"><input type="checkbox" role="switch" bind:checked={e.all_day} onchange={() => (e.remind = null)} /><b>All day</b></label>
    <div class="pair">
      <label>Starts<input type="date" value={date} required onchange={(event) => event.currentTarget.value && move({ date: event.currentTarget.value })} /></label>
      {#if !e.all_day}<label>At<input type="time" value={time} required onchange={(event) => event.currentTarget.value && move({ time: event.currentTarget.value })} /></label>{/if}
    </div>
    <div class="pair">
      <label>Ends<input type="date" bind:value={endDate} min={date} required /></label>
      {#if !e.all_day}<label>At<input type="time" bind:value={endTime} required /></label>{/if}
    </div>
    <div class="pair">
      <label>Repeats<select bind:value={e.repeat}>{#each Object.entries(repeats) as [value, name] (value)}<option {value}>{name}</option>{/each}</select></label>
      {#if e.repeat !== "never"}<label>Until<input type="date" bind:value={e.until} min={date} aria-describedby="until" /></label>{/if}
    </div>
    {#if e.repeat !== "never"}<p class="hint" id="until">Without a last day it goes on for good.{#if e.id} Changes apply to all of its days.{/if}</p>{/if}
    {#if on("reminders")}
      <label>Reminder<select bind:value={e.remind}>{#each times as [value, name] (value)}<option {value}>{name}</option>{/each}</select></label>
    {/if}
    <label>Place<input type="text" bind:value={e.place} maxlength="160" dir="auto" autocomplete="off" /></label>
    <label>Notes<textarea bind:value={e.notes} rows="2" maxlength="2000" dir="auto"></textarea></label>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <footer>
      {#if e.id}
        {#if once}<button type="button" class="link" onclick={() => remove("once")} onblur={() => (sure = "")}>{sure === "once" ? "Really only this day?" : "Remove this day"}</button>{/if}
        <button type="button" class="link" onclick={() => remove("all")} onblur={() => (sure = "")}>{sure === "all" ? "Really remove it?" : once ? "Remove all days" : "Remove"}</button>
      {/if}
      <button class="gold" disabled={!e.title.trim() || busy}>{e.id ? "Save" : "Add event"}</button>
    </footer>
  </form>
</dialog>

<style>
  dialog { margin: auto; width: min(520px, 100% - 32px); max-height: calc(100% - 32px); padding: 0; border: 0; border-radius: 28px; background: var(--eden-bg); color: var(--eden-text); }
  dialog::backdrop { background: color-mix(in srgb, var(--eden-color-night) 65%, transparent); }
  form { display: grid; gap: 14px; padding: 18px 26px 24px; }
  header { display: flex; align-items: center; }
  h2 { flex: 1; font-size: 26px; }
  header button { margin-right: -10px; }
  label { display: grid; gap: 4px; font-weight: var(--eden-weight-label); min-width: 0; }
  label :is(input, select, textarea) { font-weight: var(--eden-weight-body); width: 100%; }
  .switch { display: flex; }
  .switch input { width: 46px; }
  b { font-weight: var(--eden-weight-label); }
  textarea { padding: 12px 18px; border: 0; border-radius: var(--eden-radius-s); background: var(--eden-surface); resize: vertical; line-height: 1.5; }
  .pair { display: grid; grid-template-columns: 3fr 2fr; gap: 10px; }
  .pair > :only-child { grid-column: 1 / -1; }
  .hint { color: var(--eden-muted); margin-top: -8px; }
  footer { display: flex; align-items: center; gap: 18px; margin-top: 4px; }
  footer .gold { margin-left: auto; }
</style>
