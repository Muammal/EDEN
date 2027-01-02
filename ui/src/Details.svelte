<script lang="ts">
  // What is open beside the list: what it does, what it can do, and how it has been used.
  import { eden, invoke, on, type Page } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { DOTS, LEFT } from "./icons";
  import { lists, loadHabits, when, type Item } from "./lists.svelte";
  import Logo from "./Logo.svelte";
  import { short } from "./commands";

  let { item, turn, tryIt, connect, edit, menu, back }: {
    item: Item;
    turn: (item: Item, on: boolean) => void;
    tryIt: (item: Item) => void;
    connect: () => void;
    edit: () => void;
    /** Opens the menu with what can be done with it. */
    menu: (button: HTMLElement) => void;
    /** In a narrow window, the list is one step back. */
    back: () => void;
  } = $props();

  type Part = "details" | "more" | "status";
  let part = $state<Part>("details");
  const id = $props.id();

  const { skill, plugin, service } = $derived(item);
  const habit = $derived(lists.habits[item.key]);
  const example = $derived(skill?.example ?? plugin?.example ?? "");
  const parts = $derived<[Part, string][]>(
    item.key === "claude" || (service && !service.connected) ? [] : [["details", "Details"], ["more", skill ? "Instructions" : "Tools"], ["status", "Status"]],
  );
  const shown = $derived(parts.length ? part : "details");

  // The instructions come when they are opened, and only then.
  let text = $state("");
  let asked = 0;
  $effect(() => {
    if (!skill || shown !== "more") return;
    const now = ++asked;
    invoke<string>("skill_text", { id: skill.id })
      .then((all) => now === asked && (text = all))
      .catch((why) => now === asked && (text = `They could not be read: ${why}.`));
  });
  $effect(() => {
    void item.key;
    text = "";
  });

  /** An address, or a sentence that has its full stop already. */
  const ends = $derived(service?.way === "own" || !item.about || ".?!".includes(item.about.slice(-1)));

  const asks = { looks: "Only looks", writes: "At once", sometimes: "Sometimes asks", always: "Asks you first" };
  const tools = $derived(
    plugin ? plugin.tools.map((tool) => [tool.name, asks[tool.asks]]) : (service?.tools.map(([name, reads]) => [name, service.way !== "own" && reads ? "Only looks" : "Asks you first"]) ?? []),
  );

  const needs = $derived.by(() => {
    if (service) return tools.every(([, how]) => how === "Only looks") ? "Nothing, because it only looks." : "Everything that changes, sends or deletes something there, with a click each time.";
    const some = (kind: string) => plugin?.tools.filter((tool) => tool.asks === kind).map((tool) => tool.name) ?? [];
    if (some("always").length) return `${list(some("always"))}.`;
    if (some("sometimes").length) return "Only what you did not name yourself, or what could do harm.";
    return some("writes").length ? "Only if Eden has just read something that others wrote." : "Nothing, because it only looks.";
  });

  /** "Write a file, and change a file" */
  const list = (all: string[]) => all.map((name, i) => (i ? name.charAt(0).toLowerCase() + name.slice(1) : name)).join(" and ");

  const many = (n: number) => `About ${n.toLocaleString("en")} tokens`;
  const adds = $derived.by(() => {
    if (!item.on) return "Nothing while it is off.";
    if (skill) return on("skills") ? `${many(skill.adds)} for its name and when to use it. Its instructions, about ${skill.brings.toLocaleString("en")} more, are only sent when it is used.` : "Nothing while the plugin Skills is off.";
    if (plugin?.id === "skills") return `${many(plugin.adds + lists.skills.reduce((sum, s) => sum + (s.on ? s.adds : 0), 0))} with the skills that are on.`;
    if (plugin?.id === "memory") return `${many(plugin.adds)}, and everything in the memory.`;
    if (plugin) return `${many(plugin.adds)}.`;
    return "About 200 tokens for all connected services together.";
  });

  const pages: Record<string, string> = { calendar: "calendar", reminders: "reminders", notes: "notes", memory: "memory", folders: "work folders", skills: "skills" };

  function walk(event: KeyboardEvent) {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const at = parts.findIndex(([name]) => name === part);
    part = parts[(at + step + parts.length) % parts.length][0];
    document.getElementById(`${id}-${part}`)?.focus();
  }

  async function forget() {
    await invoke("forget_habit", { name: item.key });
    await loadHabits();
  }

  // Claude gets to Eden through a command.
  let command = $state("");
  let copied = $state(false);
  let note = $state("");
  $effect(() => {
    if (item.key === "claude" && !command) invoke<string>("claude_command").then((all) => (command = all));
  });
  async function copy() {
    await navigator.clipboard.writeText(command);
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }
  async function addToClaude() {
    note = "";
    try {
      await invoke("add_to_claude");
    } catch (why) {
      note = `That did not work: ${why}.`;
    }
  }
</script>

<button class="link back" onclick={back}><Icon path={LEFT} />Back to the list</button>
<header>
  <span class={["sign", { off: item.switches && !item.on }]}>{#if item.icon}<Icon path={item.icon} />{:else}<Logo of={service?.id ?? "claude"} name={item.name} />{/if}</span>
  <div class="title"><h1 tabindex="-1" dir="auto">{item.name}</h1><p>{item.from}</p></div>
  {#if item.switches}<label class="switch"><input type="checkbox" role="switch" checked={item.on} onchange={(e) => turn(item, e.currentTarget.checked)} aria-label={item.name} /><span>{item.on ? "On" : "Off"}</span></label>{/if}
  {#if skill || plugin || service?.connected}<button class="icon" aria-label="More for {item.name}" aria-haspopup="menu" title="More" onclick={(e) => menu(e.currentTarget)}><Icon path={DOTS} /></button>{/if}
</header>
<p class="about" dir="auto">{item.about}{ends ? "" : "."}</p>
{#if item.waits}<p class="waits">{item.waits}.</p>{/if}

<div class="row">
  {#if skill || plugin}<button class="gold" disabled={!!plugin && (!item.on || !!item.waits)} onclick={() => tryIt(item)}>Try it</button>{/if}
  {#if skill?.own}<button class="plain" onclick={edit}>Edit</button>{/if}
  {#if plugin?.page && item.on}<button class="plain" onclick={() => (eden.view = plugin.page as Page)}>Open {pages[plugin.page]}</button>{/if}
  {#if service && !service.connected}<button class="gold" onclick={connect}>Connect</button>{/if}
</div>

{#if parts.length}
  <div class="parts" role="tablist" aria-label="About {item.name}" tabindex="-1" onkeydown={walk}>
    {#each parts as [name, title] (name)}
      <button id="{id}-{name}" role="tab" aria-selected={part === name} aria-controls="{id}-panel" tabindex={part === name ? 0 : -1} class={{ here: part === name }} onclick={() => (part = name)}>{title}{#if name === "status" && habit?.problems.length}<span class="dot" title="Has recent problems"></span>{/if}</button>
    {/each}
  </div>
{/if}

<div id="{id}-panel" role={parts.length ? "tabpanel" : undefined} aria-labelledby={parts.length ? `${id}-${part}` : undefined}>
  {#if item.key === "claude"}
    <p class="small">You ask Claude, and it looks into Eden. It cannot remove anything, and has no access to your chats, memory or files. Only the Claude apps on this computer can do this. What Claude looks up goes to Anthropic.</p>
    {#if item.on}
      <h2>Claude Desktop</h2>
      <p>Claude opens and asks whether to install the extension Eden.</p>
      <div class="row"><button class="gold" onclick={addToClaude}>Add to Claude Desktop</button></div>
      <h2>Claude Code</h2>
      <p>Run this once in a terminal:</p>
      <div class="command"><code>{command}</code><button class="plain" onclick={copy}>{copied ? "Copied" : "Copy"}</button></div>
      {#if note}<p class="error" role="alert">{note}</p>{/if}
    {/if}
  {:else if service && !service.connected}
    <p class="small">You sign in on the service’s own page, so Eden never sees your password. What the service answers goes to your language model. Eden asks you with a click before it changes, sends or deletes anything there.</p>
  {:else if shown === "details"}
    <dl>
      {#if example}<div><dt>Say or type</dt><dd dir="auto">“{example}”</dd></div>{/if}
      {#if skill}
        <div><dt>When Eden uses it</dt><dd>{item.on && on("skills") ? `By itself when it fits, also when you speak, or with /${short(skill.name)}` : "Only when you choose “Try it”"}</dd></div>
      {:else}
        <div><dt>What needs your OK</dt><dd>{needs}</dd></div>
      {/if}
      <div><dt>Last used</dt><dd>{habit ? `${when(habit.last)}. ${habit.count === 1 ? "Once" : `${habit.count.toLocaleString("en")} times`} in all` : "Not yet"}</dd></div>
      {#if service}<div><dt>Your sign-in</dt><dd>Kept in the Windows Credential Manager. You can also end it on the service’s own page.</dd></div>{/if}
    </dl>
  {:else if shown === "more" && skill}
    <p class="text" dir="auto">{text}</p>
  {:else if shown === "more"}
    <ul>
      {#each tools as [name, how], i (i)}<li><span dir="auto">{name}</span><span class="how">{how}</span></li>{:else}<li>It offers no tools.</li>{/each}
    </ul>
    {#if tools.some(([, how]) => how === "At once")}<p class="small">“At once” still asks you if Eden has just read a page, a file or anything else that others wrote.</p>{/if}
  {:else}
    <dl>
      <div><dt>Last used</dt><dd>{habit ? when(habit.last) : "Not yet"}</dd></div>
      <div><dt>How often</dt><dd>{habit ? (habit.count === 1 ? "Once" : `${habit.count.toLocaleString("en")} times`) : "Never so far"}</dd></div>
      <div><dt>Added to each request</dt><dd>{adds}</dd></div>
      <div>
        <dt>Recent problems</dt>
        {#each habit?.problems ?? [] as problem, i (i)}
          <dd class="problem"><strong>{problem.what}</strong><span class="how">{when(problem.at)}</span><span class="why" dir="auto">{problem.why}</span></dd>
        {:else}<dd>None</dd>{/each}
      </div>
    </dl>
    <p class="small">Free services only allow so many tokens a minute, and a token is about four letters. These counts stay on this computer.{#if habit}&#32;<button class="link" onclick={forget}>Forget them</button>{/if}</p>
  {/if}
</div>

<style>
  .back { display: none; align-items: center; gap: 6px; margin: 0 0 12px -4px; text-decoration: none; }
  .back :global(svg) { width: 20px; height: 20px; }
  header { display: flex; align-items: center; gap: 14px; }
  .sign { display: grid; place-items: center; width: 52px; height: 52px; flex: none; border-radius: 50%; background: var(--picked); color: var(--on-picked); }
  .sign.off { background: var(--eden-surface); color: var(--eden-muted); }
  .sign :global(svg) { width: 26px; height: 26px; }
  .title { flex: 1; min-width: 0; }
  h1 { font-size: 24px; overflow-wrap: anywhere; outline: 0; }
  .title p, .how { color: var(--eden-muted); }
  .title p { line-height: 1.4; }
  .about { margin-top: 16px; overflow-wrap: anywhere; }
  .waits { margin-top: 6px; font-weight: var(--eden-weight-label); }
  .row { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 16px; }
  .row:not(:has(*)) { display: none; }
  .parts { display: flex; gap: 22px; margin: 26px 0 18px; border-bottom: 2px solid var(--line); }
  .parts button { position: relative; min-height: 42px; padding: 0; margin-bottom: -2px; border-bottom: 3px solid transparent; color: var(--eden-muted); }
  .parts button:hover { color: var(--eden-text); }
  .parts .here { border-color: var(--picked); color: var(--eden-text); font-weight: var(--eden-weight-label); }
  .dot { display: inline-block; width: 8px; height: 8px; margin-left: 7px; border-radius: 50%; background: var(--picked); }
  dl { display: grid; gap: 10px; margin: 0; }
  dl > div { padding: 12px 18px 14px; border-radius: var(--eden-radius-s); background: var(--eden-surface); }
  dt { color: var(--eden-muted); }
  dd { margin: 0; overflow-wrap: anywhere; }
  .problem { display: flex; flex-wrap: wrap; justify-content: space-between; column-gap: 16px; }
  .problem + .problem { margin-top: 10px; }
  .why { flex-basis: 100%; user-select: text; }
  .text { max-width: 68ch; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; justify-content: space-between; gap: 16px; padding: 10px 0; border-bottom: 2px solid var(--line); overflow-wrap: anywhere; }
  li .how { flex: none; }
  .small { margin-top: 16px; max-width: 62ch; }
  h2 { margin: 24px 0 4px; }
  .command { display: flex; align-items: center; gap: 10px; margin-top: 10px; }
  code { flex: 1; min-width: 0; font-size: 14px; padding: 12px 16px; border-radius: var(--eden-radius-s); background: var(--eden-surface); overflow-wrap: anywhere; user-select: all; }
  .error { margin-top: 14px; }
  @container (max-width: 640px) { .back { display: flex; } }
</style>
