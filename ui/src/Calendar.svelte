<script lang="ts">
  // The next days, the calendars they come from, and the daily briefing.
  import { eden, invoke, type Choices } from "./eden.svelte";

  type Event = { start: number; end: number; all_day: boolean; title: string; place: string };
  type Connected = { slot: number; name: string; problem: string | null };

  let calendars = $state<Connected[] | null>(null);
  let events = $state<Event[]>([]);
  let address = $state("");
  let busy = $state(false);
  let note = $state("");
  let bad = $state(false);

  async function load() {
    calendars = await invoke<Connected[]>("calendars");
    events = calendars.length ? await invoke<Event[]>("agenda") : [];
  }
  load();

  async function run(action: () => Promise<string>) {
    [busy, note, bad] = [true, "", false];
    try {
      note = await action();
    } catch (why) {
      [note, bad] = [`Not connected: ${why}.`, true];
    }
    busy = false;
    load();
  }

  const connect = () =>
    run(async () => {
      const name = await invoke<string>("add_calendar", { address });
      address = "";
      return name ? `Connected “${name}”.` : "The calendar is connected.";
    });

  const remove = (slot: number) =>
    run(async () => {
      await invoke("remove_calendar", { slot });
      return "Disconnected. The calendar itself has not changed.";
    });

  async function brief(briefing: string) {
    if (!eden.choices) return;
    const choices = { ...$state.snapshot(eden.choices), briefing };
    eden.choices = await invoke<Choices>("choose", { choices });
  }

  const midnight = (seconds: number) => new Date(seconds * 1000).setHours(0, 0, 0, 0);
  const days = $derived.by(() => {
    const today = new Date().setHours(0, 0, 0, 0);
    const found = new Map<number, Event[]>();
    for (const event of events) {
      // What has already begun belongs to today.
      const day = Math.max(midnight(event.start), today);
      found.set(day, [...(found.get(day) ?? []), event]);
    }
    return [...found].sort(([a], [b]) => a - b).map(([day, events]) => {
      const away = Math.round((day - today) / 86_400_000);
      const date = new Date(day).toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long" });
      return { name: away === 0 ? `Today, ${date}` : away === 1 ? `Tomorrow, ${date}` : date, events };
    });
  });

  const clock = (seconds: number) => new Date(seconds * 1000).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
</script>

<div class="page">
  <header><h1>Calendar</h1></header>
  <p>Ask “What’s on today?”, or “Am I free on Friday afternoon?”. Eden only reads your calendar and never changes it.</p>

  {#if calendars?.length}
    <h2>The next seven days</h2>
    {#each days as day (day.name)}
      <h3>{day.name}</h3>
      <ul>
        {#each day.events as event, i (i)}
          <li>
            <span class="time">{event.all_day ? "All day" : clock(event.start)}</span>
            <span class="what"><strong dir="auto">{event.title || "Without a title"}</strong>{#if event.place}<span class="hint" dir="auto">{event.place}</span>{/if}</span>
          </li>
        {/each}
      </ul>
    {:else}
      <p>Nothing is planned.</p>
    {/each}
  {/if}

  <h2>Briefing</h2>
  <p>Once a day, Eden tells you your appointments, reminders and the weather where you live. It needs no language model. You can also say “Good morning” to hear it.</p>
  {#if eden.choices}
    {const briefing = $derived(eden.choices.briefing)}
    <div class="row">
      <label class="switch"><input type="checkbox" role="switch" checked={!!briefing} onchange={(e) => brief(e.currentTarget.checked ? "08:00" : "")} aria-label="Daily briefing" /><span>{briefing ? "On" : "Off"}</span></label>
      {#if briefing}<label class="at">Every day at <input type="time" required value={briefing} onchange={(e) => e.currentTarget.value && brief(e.currentTarget.value)} /></label>{/if}
    </div>
    {#if briefing && !eden.choices.home}<p class="hint">For the weather, tell Eden where you live. <button class="link" onclick={() => (eden.view = "settings")}>Open Settings</button></p>{/if}
  {/if}

  <h2>Your calendars</h2>
  {#if calendars?.length}
    <ul>
      {#each calendars as calendar (calendar.slot)}
        <li>
          <span class="what"><strong dir="auto">{calendar.name}</strong>{#if calendar.problem}<span class="hint">Not up to date: {calendar.problem}</span>{/if}</span>
          <button class="link" disabled={busy} onclick={() => remove(calendar.slot)}>Disconnect</button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if calendars && calendars.length < 3}
    <form onsubmit={(e) => { e.preventDefault(); connect(); }}>
      <label for="address">{calendars.length ? "Connect another one" : "Connect a calendar"} with its private address</label>
      <div class="row">
        <input id="address" type="password" autocomplete="off" spellcheck="false" bind:value={address} placeholder="https://…, ending in .ics" />
        <button class="gold" disabled={!address.trim() || busy}>{busy ? "Reading…" : "Connect"}</button>
      </div>
    </form>
  {/if}
  {#if note}<p class={bad ? "error" : "told"} role="status">{note}</p>{/if}
  <details>
    <summary>Where do I find this address?</summary>
    <p><strong>Google Calendar:</strong> on a computer, open Settings, choose your calendar on the left, and copy the “Secret address in iCal format”.</p>
    <p><strong>Outlook.com:</strong> open Settings, Calendar, Shared calendars. Publish a calendar and copy its ICS link.</p>
    <p><strong>Apple iCloud:</strong> share a calendar as a public calendar, and copy the link.</p>
    <p>A path to an .ics file on this computer works too.</p>
  </details>
  <p class="hint">Whoever has this address can read the calendar, so Eden keeps it in the Windows Credential Manager. The briefing is put together on this computer. If you ask Eden anything else about your appointments, the ones it looks up go to your language model, and so does a briefing earlier in the same chat.</p>
</div>

<style>
  h2 { margin-top: 32px; }
  h3 { font-size: 16px; font-weight: 400; color: var(--eden-muted); margin: 16px 0 2px; }
  ul { margin: 6px 0 14px; }
  .time { flex: none; width: 76px; font-variant-numeric: tabular-nums; }
  .hint { display: block; color: var(--eden-muted); }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 20px; margin: 14px 0; }
  .at { display: flex; align-items: center; gap: 12px; }
  form label { font-weight: var(--eden-weight-label); }
  form { margin-top: 14px; }
  form .row { flex: 1 1 100%; margin-top: 4px; }
  form input { flex: 1 1 260px; }
  details { margin: 18px 0; }
  summary { cursor: pointer; font-weight: var(--eden-weight-label); }
  details p { margin-top: 10px; }
  .told, .error { margin: 14px 0; }
</style>
