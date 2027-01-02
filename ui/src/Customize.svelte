<script lang="ts">
  // Skills, plugins and connectors: a list, and beside it what is chosen there.
  import { tick, untrack } from "svelte";
  import Connector from "./Connector.svelte";
  import Details from "./Details.svelte";
  import { eden, invoke, on, openChat } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { BIN, CHECK, CROSS, DOWN, FILTER, NOTE, OPEN, PEN, PLUS, POWER, RIGHT, SEARCH, TALK } from "./icons";
  import { filters, find, items, lists, loadHabits, loadLists, loadServices, loadSkills, orders, tabs, toggle, turn as change, type Item, type Tab } from "./lists.svelte";
  import Logo from "./Logo.svelte";
  import Menu from "./Menu.svelte";
  import SkillForm from "./SkillForm.svelte";

  const tab = $derived(eden.view as Tab);
  let search = $state("");
  let box: HTMLInputElement;
  let list: HTMLElement;
  let pane: HTMLElement;
  let error = $state("");
  /** In a narrow window there is either the list or the details. */
  let opened = $state(false);
  let draft = $state<{ id: string; name: string; about: string; text: string } | null>(null);
  let folded = $state<string[]>(JSON.parse(localStorage.getItem("folded") ?? "[]"));
  $effect(() => localStorage.setItem("folded", JSON.stringify(folded)));

  const all = $derived(items(tab));
  const { found, flat } = $derived(find(all, search));
  const groups = $derived(flat ? [{ name: "", all: found }] : [...new Set(found.map((item) => item.group))].map((name) => ({ name, all: found.filter((item) => item.group === name) })));
  const chosen = $derived(all.find((item) => item.key === lists.chosen[tab]) ?? all[0]);
  /** The row that Tab goes to. */
  const entry = $derived(found.some((item) => item.key === chosen?.key && (flat || !folded.includes(item.group))) ? chosen?.key : undefined);

  $effect(() => {
    const now = tab;
    untrack(() => {
      leave();
      [search, error, opened] = ["", "", false];
      lists.tab = now;
      localStorage.setItem("customize", now);
      if (!lists.ready) loadLists();
      else if (now === "connectors") loadServices();
    });
  });
  // Eden may have used something since.
  $effect(() => {
    if (eden.look === "waiting") loadHabits();
  });

  const choose = (item: Item) => (lists.chosen[tab] = item.key);

  async function open(item: Item) {
    choose(item);
    leave();
    opened = true;
    await tick();
    pane.scrollTop = 0;
    pane.querySelector("h1")?.focus();
  }

  async function back() {
    opened = false;
    await tick();
    list.querySelector<HTMLElement>(`[data-key="${CSS.escape(chosen.key)}"]`)?.focus();
  }

  async function run(action: () => unknown, problem = "That did not work") {
    error = "";
    try {
      await action();
    } catch (why) {
      error = `${problem}: ${why}.`;
    }
  }

  const turn = (item: Item, now: boolean) => run(() => change(item, now), "Not saved");

  function tryIt(item: Item) {
    if (item.skill) eden.skill = item.skill;
    else eden.begin = item.plugin?.example ?? "";
    openChat(null);
  }

  // A skill, written or copied. What is not saved yet comes back when the user does.
  let kept: typeof draft = null;
  const write = (id = "", name = "", about = "", text = "") => ([draft, opened] = [kept?.id === id ? kept : { id, name, about, text }, true]);
  function leave() {
    if (draft?.text || draft?.name) kept = draft;
    draft = null;
  }
  async function edit(item: Item) {
    const text = await invoke<string>("skill_text", { id: item.skill!.id });
    write(item.skill!.id, item.name, item.about, text);
  }
  async function copy(item: Item) {
    const text = await invoke<string>("skill_text", { id: item.skill!.id });
    const id = await invoke<string>("write_skill", { id: "", name: `${item.name.slice(0, 33)} (copy)`, about: item.about, text });
    await loadSkills();
    lists.chosen.skills = `skill:${id}`;
    edit(all.find((other) => other.key === lists.chosen.skills)!);
  }
  function written(id: string | null) {
    if (id) lists.chosen.skills = `skill:${id}`;
    else if (!draft?.id) opened = false;
    draft = kept = null;
  }
  async function remove(item: Item) {
    await invoke(item.skill ? "remove_skill" : "disconnect_service", { id: (item.skill ?? item.service)!.id });
    await (item.skill ? loadSkills() : loadServices());
    // What is not in the list any more cannot stay open.
    if (!all.some((other) => other.key === item.key)) opened = false;
  }

  let dialog = $state<Connector>();
  let connecting = $state<string | null>(null);
  async function connect(id: string) {
    connecting = id;
    await tick();
    dialog?.open();
  }
  async function connected() {
    const before = new Set(lists.services.map((service) => service.id));
    await loadServices();
    const added = lists.services.find((service) => !before.has(service.id));
    if (added) lists.chosen.connectors = `connector:${added.id}`;
  }

  // The menu with what can be done.
  let menu: Menu;
  let about = $state<Item | null>(null);
  let sure = $state(false);
  function offer(item: Item, x: number, y: number, by: HTMLElement) {
    [about, sure] = [item, false];
    menu.open(x, y, by);
  }
  const act = (action: () => unknown) => {
    menu.close();
    run(action);
  };

  function oncontextmenu(event: MouseEvent, item: Item) {
    event.preventDefault();
    if (!item.skill && !item.plugin && !item.service) return;
    choose(item);
    const row = event.currentTarget as HTMLElement;
    const { left, bottom } = row.getBoundingClientRect();
    // The key for the menu has no place of its own.
    const key = event.button !== 2;
    offer(item, key ? left + 20 : event.clientX, key ? bottom : event.clientY, row.querySelector<HTMLElement>("button")!);
  }

  let filter: Menu;
  function openFilter(event: MouseEvent) {
    const by = event.currentTarget as HTMLElement;
    const { left, bottom } = by.getBoundingClientRect();
    filter.open(left, bottom + 6, by);
  }
  const typed = $derived(search.toLowerCase().split(/\s+/));

  const fold = (name: string) => (folded = folded.includes(name) ? folded.filter((other) => other !== name) : [...folded, name]);

  function go(row?: HTMLElement) {
    row?.focus();
    // The name of a group stays in sight while its rows go by, so the browser
    // believes that there is nothing to scroll.
    const group = row?.dataset.row && row.parentElement;
    if (group && group.offsetTop < list.scrollTop) list.scrollTop = group.offsetTop;
  }

  function walk(event: KeyboardEvent) {
    const from = event.target as HTMLElement;
    // After a click on a switch, the keys go on from its row.
    const row = from.closest<HTMLElement>("[data-row]") ?? from.closest("li")?.querySelector<HTMLElement>("[data-row]");
    if (!row || event.ctrlKey || event.altKey || event.metaKey) return;
    const rows = [...list.querySelectorAll<HTMLElement>("[data-row]")];
    const at = rows.indexOf(row);
    const item = found.find((other) => other.key === row.dataset.key);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: rows.length - 1, PageDown: Math.min(at + 10, rows.length - 1), PageUp: Math.max(at - 10, 0) }[event.key];
    if (to !== undefined) {
      if (to < 0) box.focus();
      else go(rows[to]);
    } else if (event.key === " " && item && from === row) {
      if (item.switches && !event.repeat) turn(item, !item.on);
    } else if (event.key === "ArrowLeft" && !flat) {
      if (item) go(rows.findLast((other, i) => i < at && !other.dataset.key));
      else if (!folded.includes(row.dataset.row!)) fold(row.dataset.row!);
    } else if (event.key === "ArrowRight" && !item) {
      if (folded.includes(row.dataset.row!)) fold(row.dataset.row!);
      else go(rows[at + 1]);
    } else return;
    event.preventDefault();
  }

  function searching(event: KeyboardEvent) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      list.querySelector<HTMLElement>("[data-key]")?.focus();
    } else if (event.key === "Enter" && found.length) open(found[0]);
    else if (event.key === "Escape" && search) {
      event.preventDefault();
      search = "";
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.ctrlKey && event.key.toLowerCase() === "f") {
      event.preventDefault();
      opened = false;
      tick().then(() => box.select());
    } else if (event.key === "Escape" && !event.defaultPrevented && opened && pane.contains(event.target as Node) && !list.offsetParent) back();
  }
</script>

<svelte:window {onkeydown} />

<div class={["customize", { opened }]}>
  <div class="head">
    <nav aria-label="Customize">
      {#each tabs as { tab: page, name } (page)}
        <button class={{ here: tab === page }} aria-current={tab === page ? "page" : undefined} onclick={() => (eden.view = page)}>{name}</button>
      {/each}
    </nav>
    {#if tab === "skills"}<button class="plain add" onclick={() => write()}><Icon path={PLUS} />Write a skill</button>{/if}
    {#if tab === "connectors"}<button class="plain add" onclick={() => connect("new")}><Icon path={PLUS} />Add your own</button>{/if}
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  <div class="side">
    <div class="search">
      <Icon path={SEARCH} />
      <input type="text" bind:this={box} bind:value={search} onkeydown={searching} placeholder="Search {tab}" aria-label="Search {tab}" spellcheck="false" autocomplete="off" />
      {#if search}<button aria-label="Clear the search" title="Clear" onclick={() => { search = ""; box.focus(); }}><Icon path={CROSS} /></button>{/if}
      <button class={{ set: typed.some((word) => word.startsWith("@")) }} aria-label="Filter and sort" aria-haspopup="menu" title="Filter and sort" onclick={openFilter}><Icon path={FILTER} /></button>
    </div>
    {#if tab === "skills" && eden.choices && !on("skills")}
      <p class="hint">The plugin Skills is off, so Eden does not choose any of these by itself. <button class="link" onclick={() => run(() => change(items("plugins").find((p) => p.key === "plugin:skills")!, true))}>Turn it on</button></p>
    {/if}
    <!-- The rows are buttons. This only moves between them. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="list" bind:this={list} onkeydown={walk}>
      {#each groups as group (group.name)}
        {const shut = $derived(!flat && folded.includes(group.name))}
        <div>
        {#if !flat}
          <button class="group" data-row={group.name} tabindex={entry ? -1 : 0} aria-expanded={!shut} onclick={() => fold(group.name)}><Icon path={shut ? RIGHT : DOWN} /><span>{group.name}</span><span class="count">{group.all.length}</span></button>
        {/if}
        {#if !shut}
          <ul aria-label={group.name || "Found"}>
            {#each group.all as item, i (item.key)}
              <li class={{ chosen: item.key === chosen?.key, off: item.switches && !item.on }} oncontextmenu={(event) => oncontextmenu(event, item)}>
                <button class="main" data-row data-key={item.key} tabindex={item.key === entry || (flat && !entry && i === 0) ? 0 : -1} aria-current={item.key === chosen?.key ? "true" : undefined} onfocus={() => { choose(item); leave(); }} onclick={() => open(item)}>
                  <span class="sign">{#if item.icon}<Icon path={item.icon} />{:else}<Logo of={item.service?.id ?? "claude"} name={item.name} />{/if}</span>
                  <span class="words"><strong dir="auto">{item.name}</strong><span class="about" dir="auto">{item.waits ?? item.about}</span></span>
                </button>
                {#if item.switches}<label class="switch small"><input type="checkbox" role="switch" tabindex="-1" checked={item.on} onchange={(event) => turn(item, event.currentTarget.checked)} aria-label={item.name} /></label>
                {:else if item.service}<button class="connect" tabindex="-1" aria-label="Connect {item.name}" onclick={() => { choose(item); connect(item.service!.id); }}>Connect</button>{/if}
              </li>
            {/each}
          </ul>
        {/if}
        </div>
      {/each}
      {#if lists.ready && !found.length}
        <p class="hint">{search.trim() ? `Nothing here fits “${search.trim()}”.` : "There is nothing here yet."} {#if search.trim()}<button class="link" onclick={() => { search = ""; box.focus(); }}>Show all</button>{/if}</p>
      {/if}
    </div>
    <p class="heard" role="status">{search.trim() ? `${found.length} found` : ""}</p>
  </div>

  <section class="pane" bind:this={pane} aria-label="Details">
    <div class="inside">
      {#if draft}
        <SkillForm bind:draft done={written} />
      {:else if chosen}
        <Details item={chosen} {turn} {tryIt} {back} connect={() => connect(chosen.service!.id)} edit={() => run(() => edit(chosen))} menu={(by) => { const { right, bottom } = by.getBoundingClientRect(); offer(chosen, right - 256, bottom + 4, by); }} />
      {/if}
    </div>
  </section>
</div>

<Menu bind:this={menu} label={about ? `For ${about.name}` : "Menu"}>
  {#if about}
    {const item = $derived(about)}
    {#if item.skill || (item.plugin && item.on && !item.waits)}<button role="menuitem" onclick={() => act(() => tryIt(item))}><Icon path={TALK} /><span>Try it</span></button>{/if}
    {#if item.switches}<button role="menuitem" onclick={() => act(() => change(item, !item.on))}><Icon path={POWER} /><span>{item.on ? "Turn off" : "Turn on"}</span></button>{/if}
    {#if item.plugin?.page && item.on}<button role="menuitem" onclick={() => act(() => (eden.view = item.plugin!.page as typeof eden.view))}><Icon path={OPEN} /><span>Open its page</span></button>{/if}
    {#if item.skill?.own}<button role="menuitem" onclick={() => act(() => edit(item))}><Icon path={PEN} /><span>Edit</span></button>{/if}
    {#if item.skill}<button role="menuitem" onclick={() => act(() => copy(item))}><Icon path={NOTE} /><span>{item.own ? "Copy" : "Copy to make it yours"}</span></button>{/if}
    {#if item.service && !item.service.connected}<button role="menuitem" onclick={() => act(() => connect(item.service!.id))}><Icon path={PLUS} /><span>Connect</span></button>{/if}
    {#if item.skill?.own || item.service?.connected}
      <button role="menuitem" class={{ sure }} onclick={() => (sure ? act(() => remove(item)) : (sure = true))}><Icon path={BIN} /><span>{item.skill ? (sure ? "Really delete it?" : "Delete") : sure ? "Really disconnect?" : "Disconnect"}</span></button>
    {/if}
  {/if}
</Menu>

<Menu bind:this={filter} label="Filter and sort">
  {#each filters as { word, name } (word)}
    {const set = $derived(typed.includes(word))}
    <button role="menuitemcheckbox" aria-checked={set} onclick={() => { search = toggle(search, word, word === "@on" ? ["@off"] : word === "@off" ? ["@on"] : []); filter.close(); }}><span>{name}</span><small>{word}</small>{#if set}<Icon path={CHECK} />{/if}</button>
  {/each}
  <hr />
  {#each orders as { word, name } (word)}
    {const set = $derived(typed.includes(word))}
    <button role="menuitemcheckbox" aria-checked={set} onclick={() => { search = toggle(search, word, orders.map((order) => order.word)); filter.close(); }}><span>{name}</span><small>{word}</small>{#if set}<Icon path={CHECK} />{/if}</button>
  {/each}
</Menu>

{#if connecting}{#key connecting}<Connector bind:this={dialog} connector={lists.services.find((service) => service.id === connecting) ?? null} google={lists.google} node={lists.node} changed={connected} />{/key}{/if}

<style>
  .customize { flex: 1; min-height: 0; display: grid; grid-template: auto auto minmax(0, 1fr) / minmax(0, 2fr) minmax(0, 3fr); container-type: inline-size; padding-top: 4px; }
  .head { grid-column: 1 / -1; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; padding: 0 24px 12px; }
  nav { display: flex; flex-wrap: wrap; gap: 4px; }
  nav button { min-height: 40px; padding: 0 14px; border-radius: var(--eden-radius-pill); transition: background var(--eden-fast); }
  nav button:hover { background: var(--eden-surface); }
  nav .here, nav .here:hover { background: var(--picked); color: var(--on-picked); font-weight: var(--eden-weight-label); }
  .add { display: flex; align-items: center; gap: 8px; min-height: 40px; padding: 0 18px 0 14px; }
  .add :global(svg) { width: 20px; height: 20px; }
  .error { grid-column: 1 / -1; margin: 0 24px 12px; }
  .side { grid-row: 3; display: flex; flex-direction: column; min-height: 0; border-right: 2px solid var(--line); }
  .search { display: flex; align-items: center; margin: 0 14px 8px 24px; padding: 0 6px 0 14px; border-radius: var(--eden-radius-pill); background: var(--eden-surface); flex: none; }
  .search:focus-within { outline: 3px solid var(--eden-focus); outline-offset: 2px; }
  .search input { flex: 1; min-height: 42px; padding: 0 8px; background: none; outline: 0; }
  .search :global(svg) { width: 20px; height: 20px; flex: none; }
  .search button { display: grid; place-items: center; width: 34px; height: 34px; flex: none; border-radius: 50%; }
  .search button:hover { background: var(--eden-bg); }
  .search .set, .search .set:hover { background: var(--picked); color: var(--on-picked); }
  .list { position: relative; flex: 1; min-height: 0; overflow-y: auto; padding: 4px 8px 24px 18px; scroll-padding: 42px 0 8px; }
  .group { position: sticky; top: -4px; z-index: 1; display: flex; align-items: center; gap: 6px; width: 100%; min-height: 34px; padding: 0 8px 0 2px; border-radius: 10px; background: var(--eden-bg); text-align: left; font-weight: var(--eden-weight-label); }
  .group:hover { background: var(--eden-surface); }
  .group :global(svg) { width: 18px; height: 18px; flex: none; }
  .count { margin-left: auto; color: var(--eden-muted); font-weight: var(--eden-weight-body); font-variant-numeric: tabular-nums; }
  ul { list-style: none; margin: 0 0 8px; padding: 0; }
  /* Rows that are out of sight are not drawn, so that long lists stay quick. */
  li { display: flex; align-items: center; height: 52px; padding-right: 8px; border-radius: 14px; content-visibility: auto; contain-intrinsic-height: 52px; }
  li:hover, li.chosen { background: var(--eden-surface); }
  .main { flex: 1; min-width: 0; align-self: stretch; display: flex; align-items: center; gap: 12px; padding: 0 10px 0 8px; border-radius: 14px; text-align: left; }
  .main:focus-visible, .group:focus-visible { outline-offset: -3px; }
  .sign { display: grid; place-items: center; width: 34px; height: 34px; flex: none; border-radius: 50%; background: var(--picked); color: var(--on-picked); }
  .off .sign { background: none; color: var(--eden-muted); }
  .sign :global(svg) { width: 19px; height: 19px; }
  .words { min-width: 0; line-height: 1.35; }
  .words > * { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .about { color: var(--eden-muted); font-size: 14px; }
  .switch.small input { width: 36px; min-height: 22px; height: 22px; }
  .switch.small input::before { top: 2px; left: 2px; width: 14px; height: 14px; }
  .switch.small input:checked::before { transform: translateX(14px); }
  /* The switch is small, and what can be clicked is not. */
  .switch.small { padding: 10px 2px 10px 6px; }
  .connect { flex: none; min-height: 32px; padding: 0 12px; border-radius: var(--eden-radius-pill); font-size: 14px; font-weight: var(--eden-weight-label); border: 2px solid var(--line); }
  .chosen .connect { border-color: var(--eden-muted); }
  .connect:hover { background: var(--picked); color: var(--on-picked); }
  .hint { padding: 8px 12px 12px; }
  .side > .hint { padding: 4px 14px 10px 24px; }
  .heard { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .pane { grid-row: 3; overflow-y: auto; }
  .inside { max-width: 640px; padding: 6px 28px 40px; }
  small { color: var(--eden-color-sun); font-size: 14px; }
  hr { margin: 6px 12px; border: 0; border-top: 1px solid var(--eden-color-honey); }

  /* A narrow window shows one or the other. */
  @container (max-width: 640px) {
    .side, .pane { grid-column: 1 / -1; }
    .side { border: 0; }
    .opened .side { display: none; }
    .customize:not(.opened) .pane { display: none; }
  }
</style>
