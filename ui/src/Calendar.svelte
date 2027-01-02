<script lang="ts">
  // The user's own calendar with a month to click in, the calendars that are
  // connected to it, and the daily briefing.
  import { dateOf, day, later, timeOf, weeksOf } from "./dates";
  import { choose, eden, invoke, on } from "./eden.svelte";
  import EventForm from "./EventForm.svelte";
  import Icon from "./Icon.svelte";
  import { LEFT, PLUS, RIGHT } from "./icons";
  import { lists } from "./lists.svelte";

  /** `own` is the number of an event in the user's own calendar. Others are from `calendar`. */
  type Event = { start: number; end: number; all_day: boolean; title: string; place: string; own: number | null; calendar: string };
  type Connected = { slot: number; name: string; problem: string | null };

  const today = dateOf(new Date());
  let calendars = $state<Connected[] | null>(null);
  let events = $state<Event[]>([]);
  let month = $state(day(today));
  let chosen = $state(today);
  let form = $state<EventForm>();
  let address = $state("");
  let busy = $state(false);
  let note = $state("");
  let bad = $state(false);

  const weeks = $derived(weeksOf(month));
  const from = $derived(dateOf(weeks[0][0]));

  async function load(from: string) {
    const found = await invoke<Event[]>("events", { from, days: 42 });
    if (from === dateOf(weeks[0][0])) events = found;
    calendars = await invoke<Connected[]>("calendars");
  }
  $effect(() => {
    void eden.noted;
    load(from);
  });

  /** The events of each day, by its date. */
  const byDay = $derived.by(() => {
    const all: Record<string, Event[]> = {};
    for (const event of events) {
      let at = new Date(event.start * 1000);
      // An event over several days is on each of them.
      for (let i = 0; i < 60; i++) {
        (all[dateOf(at)] ??= []).push(event);
        at = later(at, 1);
        if (at.getTime() >= event.end * 1000) break;
      }
    }
    return all;
  });
  const list = $derived(byDay[chosen] ?? []);

  const long = (date: string) => day(date).toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long", year: date.slice(0, 4) === today.slice(0, 4) ? undefined : "numeric" });
  const title = $derived(month.toLocaleDateString("en-GB", { month: "long", year: "numeric" }));

  function pick(date: Date) {
    chosen = dateOf(date);
    if (date.getMonth() !== month.getMonth()) month = date;
  }
  function turn(months: number) {
    month = new Date(month.getFullYear(), month.getMonth() + months, 1);
    chosen = month.getMonth() === new Date().getMonth() && month.getFullYear() === new Date().getFullYear() ? today : dateOf(month);
  }
  function go(date: string) {
    [month, chosen] = [day(date), date];
    load(dateOf(weeksOf(day(date))[0][0]));
  }

  function onkeydown(event: KeyboardEvent) {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[event.key];
    if (!step) return;
    event.preventDefault();
    pick(later(day(chosen), step));
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-day="${chosen}"]`)?.focus());
  }

  const hours = (event: Event) => {
    if (event.all_day) return "All day";
    const [start, end] = [new Date(event.start * 1000), new Date(event.end * 1000)];
    // Of an event over several days, only the time that is on this day counts.
    return dateOf(start) === chosen ? timeOf(start) : dateOf(end) === chosen ? `Until ${timeOf(end)}` : "All day";
  };

  async function exportAll() {
    try {
      const path = await invoke<string | null>("export_calendar");
      if (path) [note, bad] = [`Saved as ${path}. Google Calendar, Outlook and Apple Calendar can import this file.`, false];
    } catch (why) {
      [note, bad] = [`Not saved: ${why}.`, true];
    }
  }

  async function run(action: () => Promise<string>) {
    [busy, note, bad] = [true, "", false];
    try {
      note = await action();
    } catch (why) {
      [note, bad] = [`Not connected: ${why}.`, true];
    }
    busy = false;
    load(from);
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

  const brief = (briefing: string) => choose({ briefing });
  const before = [
    { value: -1, name: "Never" },
    { value: 0, name: "When they begin" },
    { value: 5, name: "5 minutes before" },
    { value: 10, name: "10 minutes before" },
    { value: 15, name: "15 minutes before" },
    { value: 30, name: "30 minutes before" },
    { value: 60, name: "1 hour before" },
    { value: 1440, name: "1 day before" },
  ];
  /** Another number can be in the settings file. */
  const minutes = $derived.by(() => {
    const now = eden.choices?.event_minutes ?? 10;
    return before.some((b) => b.value === now) ? before : [...before, { value: now, name: `${now} minutes before` }];
  });
</script>

<div class="page">
  <header><h1>Calendar</h1></header>
  <div class="bar">
    <button class="icon" aria-label="The month before" onclick={() => turn(-1)}><Icon path={LEFT} /></button>
    <h2 aria-live="polite">{title}</h2>
    <button class="icon" aria-label="The next month" onclick={() => turn(1)}><Icon path={RIGHT} /></button>
    {#if chosen !== today}<button class="link" onclick={() => go(today)}>Today</button>{/if}
    <button class="gold new" onclick={() => form?.add(chosen)}><Icon path={PLUS} />New event</button>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <table role="grid" aria-label={title} {onkeydown}>
    <thead><tr>{#each weeks[0] as d (d.getDay())}<th abbr={d.toLocaleDateString("en-GB", { weekday: "long" })}>{d.toLocaleDateString("en-GB", { weekday: "short" })}</th>{/each}</tr></thead>
    <tbody>
      {#each weeks as week (week[0].getTime())}
        <tr>
          {#each week as d (d.getTime())}
            {const date = $derived(dateOf(d))}
            {const all = $derived(byDay[date] ?? [])}
            <td aria-selected={date === chosen}>
              <button data-day={date} class={{ other: d.getMonth() !== month.getMonth(), today: date === today, chosen: date === chosen }} tabindex={date === chosen ? 0 : -1} aria-label="{long(date)}, {all.length === 1 ? '1 event' : `${all.length} events`}" onclick={() => pick(d)} ondblclick={() => form?.add(date)}>
                <span class="number">{d.getDate()}</span>
                {#each all.slice(0, all.length > 2 ? 1 : 2) as event, i (i)}<span class={["bit", { own: event.own }]}>{event.title || "Event"}</span>{/each}
                {#if all.length > 2}<span class="bit more">{all.length - 1} more</span>{/if}
              </button>
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>

  <h2>{chosen === today ? "Today, " : ""}{long(chosen)}</h2>
  <ul>
    {#each list as event, i (i)}
      <li>
        <span class="time">{hours(event)}</span>
        <span class="what"><strong dir="auto">{event.title || "Without a title"}</strong>{#if event.place}<span class="hint" dir="auto">{event.place}</span>{/if}{#if event.calendar}<span class="hint" dir="auto">From {event.calendar}</span>{/if}</span>
        {#if event.own}<button class="link" onclick={() => form?.change(event.own!, event.start)} aria-label="Change “{event.title}”">Change</button>{/if}
      </li>
    {:else}
      <li class="nothing">Nothing is planned. <button class="link" onclick={() => form?.add(chosen)}>Add an event</button></li>
    {/each}
  </ul>
  <p class="hint">Or say “put the dentist on Friday at 3”, “move it to Monday”, or “am I free on Friday afternoon?”.</p>

  {#if eden.choices && on("reminders")}
    <h2>Reminders</h2>
    <div class="row">
      <label class="at">Remind me of appointments
        <select value={eden.choices.event_minutes} onchange={(e) => choose({ event_minutes: Number(e.currentTarget.value) })}>{#each minutes as { value, name } (value)}<option {value}>{name}</option>{/each}</select>
      </label>
    </div>
    <p class="hint">This counts for connected calendars too. Each event of your own can have another time.</p>
  {:else if eden.choices}
    <h2>Reminders</h2>
    <p>Eden does not remind you of appointments while the plugin Reminders is off. <button class="link" onclick={() => { lists.chosen.plugins = "plugin:reminders"; eden.view = "plugins"; }}>Open Plugins</button></p>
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

  <h2>Your other calendars</h2>
  <p>Connect Google Calendar, Outlook or Apple Calendar, and their appointments show up above. Eden can only read these. New events go into Eden’s own calendar.</p>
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
  <p><button class="link" onclick={exportAll}>Save Eden’s calendar as a file</button> to import it into another one.</p>
  <p class="hint">Whoever has this address can read the calendar, so Eden keeps it in the Windows Credential Manager. The briefing is put together on this computer. If you ask Eden anything else about your appointments, the ones it looks up go to your language model, and so does a briefing earlier in the same chat.</p>
</div>

<EventForm bind:this={form} changed={go} />

<style>
  h2 { margin-top: 32px; }
  ul { margin: 6px 0 14px; }
  .bar { display: flex; align-items: center; gap: 4px; margin-top: 8px; }
  .bar h2 { margin: 0; min-width: 172px; text-align: center; }
  .bar .icon { width: 40px; height: 40px; }
  .bar .link { margin-left: 8px; }
  .new { display: flex; align-items: center; gap: 8px; margin-left: auto; padding: 0 22px 0 16px; }
  .new :global(svg) { width: 20px; height: 20px; }
  table { width: 100%; table-layout: fixed; border-spacing: 4px; margin: 10px -4px 0; width: calc(100% + 8px); }
  th { font-weight: var(--eden-weight-body); color: var(--eden-muted); padding: 4px 0; }
  td { padding: 0; }
  td button { display: flex; flex-direction: column; align-items: stretch; gap: 2px; width: 100%; height: 78px; padding: 6px; border-radius: 14px; background: var(--eden-surface); text-align: start; overflow: hidden; }
  td button:hover { outline: 2px solid var(--picked); outline-offset: -2px; }
  td button:focus-visible { outline: 3px solid var(--eden-focus); outline-offset: 1px; }
  .number { align-self: flex-start; min-width: 26px; height: 26px; padding: 0 5px; border-radius: 13px; text-align: center; line-height: 26px; font-variant-numeric: tabular-nums; }
  .other { background: none; color: var(--eden-muted); }
  .today .number { background: var(--eden-color-gold); color: var(--eden-color-night); font-weight: var(--eden-weight-title); }
  td .chosen { outline: 3px solid var(--picked); outline-offset: -3px; }
  .bit { font-size: 13px; line-height: 18px; padding: 0 5px; border-radius: 6px; white-space: nowrap; overflow: hidden; box-shadow: inset 0 0 0 1px var(--eden-muted); }
  .bit.own { background: var(--eden-color-gold); color: var(--eden-color-night); box-shadow: none; }
  .bit.more { box-shadow: none; }
  .time { flex: none; width: 92px; font-variant-numeric: tabular-nums; }
  .hint { display: block; color: var(--eden-muted); }
  .nothing { gap: 8px !important; }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 20px; margin: 14px 0; }
  .at { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  form label { font-weight: var(--eden-weight-label); }
  form { margin-top: 14px; }
  form .row { flex: 1 1 100%; margin-top: 4px; }
  form input { flex: 1 1 260px; }
  details { margin: 18px 0; }
  summary { cursor: pointer; font-weight: var(--eden-weight-label); }
  details p { margin-top: 10px; }
  .told, .error { margin: 14px 0; }
</style>
