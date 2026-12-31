<script lang="ts">
  // What Eden can do, each with a switch.
  import { choose, eden, invoke, on, type Page, type Plugin } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { BELL, CALENDAR, FOLDER, GLOBE, MEMORY, NOTE, SKILLS } from "./icons";

  let all = $state<Plugin[]>([]);
  let error = $state("");
  invoke<Plugin[]>("plugins").then((list) => (all = list));

  const groups = $derived([...new Set(all.map((p) => p.group))].map((name) => ({ name, list: all.filter((p) => p.group === name) })));

  const icons: Record<string, string> = {
    calendar: CALENDAR,
    reminders: BELL,
    notes: NOTE,
    web: GLOBE,
    memory: MEMORY,
    skills: SKILLS,
    folders: FOLDER,
    focus: "M7 4h10M7 20h10M8 4c0 5 8 6 8 11v5M16 4c0 5-8 6-8 11v5",
    weather: "M7 18a4 4 0 0 1 .4-8A5.5 5.5 0 0 1 18 11.5a3.3 3.3 0 0 1-.5 6.5z",
    money: "M4 8h14l-3-3M20 16H6l3 3",
    apps: "M4 5h16v14H4zM4 9h16M7 7h.01",
    sound: "M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0M19 16a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0",
    screen: "M3 5h18v12H3zM9 21h6M12 17v4",
    control: "M6 4l12 7-5 1.5L10.500 18z",
  };

  async function turn(plugin: Plugin, now: boolean) {
    error = "";
    const off = eden.choices!.plugins_off.filter((id) => id !== plugin.id);
    try {
      await choose({ plugins_off: now ? off : [...off, plugin.id] });
    } catch (why) {
      error = `Not saved: ${why}.`;
    }
  }
</script>

<div class="page">
  <header><h1>Plugins</h1></header>
  <p>Each one is something Eden can do. What you switch off leaves the menu, and Eden no longer uses it. Nothing is deleted. Fewer plugins also use up less of your free requests. You can also say “turn off the calendar plugin”.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if eden.choices}
    {#each groups as group (group.name)}
      <h2>{group.name}</h2>
      <ul>
        {#each group.list as p (p.id)}
          {const lacks = $derived(p.id === "focus" && on("focus") && !on("reminders"))}
          <li class={{ off: !on(p.id) || lacks }}>
            <span class="sign"><Icon path={icons[p.id]} /></span>
            <span class="what">
              <strong>{p.name}</strong>
              <span class="hint">{p.about}. “{p.example}”</span>
              {#if lacks}<span class="hint">Waits until Reminders is on.</span>{/if}
              {#if p.page && on(p.id)}<button class="link" onclick={() => (eden.view = p.page as Page)}>Open {p.name}</button>{/if}
            </span>
            <label class="switch"><input type="checkbox" role="switch" checked={on(p.id)} onchange={(e) => turn(p, e.currentTarget.checked)} aria-label={p.name} /><span>{on(p.id) ? "On" : "Off"}</span></label>
          </li>
        {/each}
      </ul>
    {/each}
  {/if}
</div>

<style>
  .page ul li { align-items: flex-start; gap: 16px; }
  .hint { display: block; color: var(--eden-muted); }
  .sign { display: grid; place-items: center; width: 44px; height: 44px; flex: none; border-radius: 50%; background: var(--picked); color: var(--on-picked); }
  .sign :global(svg) { width: 22px; height: 22px; }
  .off .sign { background: var(--eden-surface); color: var(--eden-muted); }
  .switch { padding-top: 6px; }
  .link { padding: 4px 0; }
</style>
