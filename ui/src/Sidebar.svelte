<script lang="ts">
  // The bar at the side: the chats, and the pages below them. It shrinks to a
  // narrow strip of icons, and the list of pages folds away by itself too.
  import { tick, untrack } from "svelte";
  import Chats from "./Chats.svelte";
  import { eden, on, openChat, type Page } from "./eden.svelte";
  import { settings } from "./SettingsTabs.svelte";
  import Icon from "./Icon.svelte";
  import { lists, tabs } from "./lists.svelte";
  import Search from "./Search.svelte";
  import { BELL, CALENDAR, FOLDER, MEMORY, NEW_FOLDER, NOTE, SKILLS } from "./icons";
  import logo from "./identity/logo.svg?raw";

  let { close }: { close: () => void } = $props();
  let chats = $state<Chats>();
  /** What is being searched for. The results take the place of the chats. */
  let words = $state("");
  let small = $state(localStorage.getItem("bar") === "small");
  let folded = $state(localStorage.getItem("pages") === "folded");
  // The browser needs the room, so the bar makes way for it in smaller windows.
  let made = false;
  $effect(() => {
    if (eden.browser && !untrack(() => small) && innerWidth < 1300) made = small = true;
    else if (!eden.browser && made) made = small = false;
  });
  $effect(() => {
    if (!made) localStorage.setItem("bar", small ? "small" : "large");
  });
  $effect(() => localStorage.setItem("pages", folded ? "folded" : "open"));

  /** The page of a plugin is only there while the plugin is on. */
  const all: { page: Page; name: string; icon: string; plugin?: string }[] = [
    { page: "calendar", name: "Calendar", icon: CALENDAR, plugin: "calendar" },
    { page: "reminders", name: "Reminders", icon: BELL, plugin: "reminders" },
    { page: "notes", name: "Notes", icon: NOTE, plugin: "notes" },
    { page: "memory", name: "Memory", icon: MEMORY, plugin: "memory" },
    { page: "folders", name: "Work folders", icon: FOLDER, plugin: "folders" },
    { page: "skills", name: "Customize", icon: SKILLS },
    { page: "activity", name: "Activity", icon: "M4 6h2M4 12h2M4 18h2M10 6h10M10 12h10M10 18h10" },
    { page: "settings", name: "Settings", icon: "M4 7h9M19 7h1M4 17h1M11 17h9M16 4.5v5M8 14.5v5" },
  ];

  const pages = $derived(all.filter(({ plugin }) => !plugin || on(plugin)));

  const here = (page: Page) =>
    eden.view === page || (page === "settings" && settings.some((s) => s.page === eden.view)) || (page === "skills" && tabs.some((t) => t.tab === eden.view));

  function open(id: number | null) {
    openChat(id);
    close();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<aside class={["chats", "night", { small }]}>
  <div class="top">
    <!-- The word is white on a dark bar, and night on a light one. -->
    <span class="logo" role="img" aria-label="Eden">{@html logo.replaceAll(/#ffffff/gi, "currentColor")}</span>
    <button class="icon shrink" aria-expanded={!small} aria-label={small ? "Expand the side bar" : "Shrink the side bar"} title={small ? "Expand" : "Shrink"} onclick={() => { made = false; small = !small; }}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 5h16v14H4zM9.5 5v14" /><path d={small ? "m13.5 9.5 2.5 2.5-2.5 2.5" : "m16 9.5-2.5 2.5 2.5 2.5"} /></svg>
    </button>
  </div>
  <div class="start">
    <button class="new" title={small ? "New chat" : undefined} onclick={() => open(null)}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14" /></svg>
      <span>New chat</span>
    </button>
    <button class="new sort" aria-label="New chat folder" title="New chat folder" onclick={async () => { words = ""; await tick(); chats?.newFolder(); }}><Icon path={NEW_FOLDER} /></button>
  </div>
  <div class="search"><Search bind:words {close} /></div>
  {#if !words.trim()}<div class="list"><Chats bind:this={chats} {open} {close} /></div>{/if}
  <button class="fold" aria-expanded={!folded} aria-controls="pages" onclick={() => (folded = !folded)}>
    <span>Menu</span>
    <svg class={{ folded }} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m7 10 5 5 5-5" /></svg>
  </button>
  <div id="pages" class={{ folded }}>
    {#each pages as { page, name, icon } (page)}
      <button class={["place", { current: here(page) }]} title={small ? name : undefined} aria-current={here(page) ? "page" : undefined} onclick={() => { eden.view = page === "skills" ? lists.tab : page; close(); }}>
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d={icon} /></svg>
        <span>{name}</span>
      </button>
    {/each}
  </div>
</aside>

<style>
  aside {
    width: 272px;
    flex: none;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--line);
    padding: 18px 12px 14px;
    transition: width var(--eden-morph) var(--eden-ease);
  }
  .top { display: flex; align-items: center; justify-content: space-between; height: 44px; margin-bottom: 16px; overflow: hidden; flex: none; }
  /* The clear space around the logo is two rays wide. */
  .logo { margin-left: 12px; }
  .logo > :global(svg) { display: block; width: 112px; height: 36px; }
  .logo > :global(svg svg) { width: revert-layer; height: revert-layer; }
  .new, .place, .fold { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 38px; padding: 0 14px; border-radius: 14px; text-align: left; flex: none; transition: background var(--eden-fast); }
  .start { display: flex; gap: 6px; flex: none; }
  .new { font-weight: var(--eden-weight-label); }
  .start .new { flex: 1; width: auto; min-width: 0; }
  .start .sort { flex: 0 0 46px; justify-content: center; padding: 0; }
  .new, .new:hover { background: var(--button); }
  .place:hover, .fold:hover, .place.current { background: var(--eden-surface); }
  .place.current { font-weight: var(--eden-weight-label); }
  span { overflow: hidden; white-space: nowrap; }
  aside :global(svg) { width: 21px; height: 21px; flex: none; }
  .new :global(svg), .place.current svg { color: light-dark(var(--eden-muted), var(--eden-accent)); }
  .search { display: contents; }
  .list { flex: 1 1 0; min-height: 110px; display: flex; flex-direction: column; }
  .fold { justify-content: space-between; color: var(--eden-muted); }
  .fold svg { transition: transform var(--eden-morph) var(--eden-ease); }
  .fold svg.folded { transform: rotate(180deg); }
  #pages { flex: 0 1 auto; min-height: 0; overflow-y: auto; }
  #pages.folded { display: none; }
  button:focus-visible { outline-offset: -3px; }

  /* A narrow window shows the whole bar over the page instead, when asked. */
  @media (max-width: 820px) { .shrink { display: none; } }
  @media (min-width: 821px) {
    .small { width: 70px; }
    .small :is(.logo, .list, .fold, .sort, .search) { display: none; }
    .small .top { justify-content: center; }
    .small :is(.new, .place) { justify-content: center; padding: 0; }
    /* The names are still there for screen readers. */
    .small span { position: absolute; width: 1px; height: 1px; clip-path: inset(50%); }
    .small .start { margin-bottom: auto; }
    .small #pages { display: block; }
  }
</style>
