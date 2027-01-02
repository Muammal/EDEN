<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import About from "./About.svelte";
  import Activity from "./Activity.svelte";
  import Approval from "./Approval.svelte";
  import Browser from "./Browser.svelte";
  import Calendar from "./Calendar.svelte";
  import Composer from "./Composer.svelte";
  import Customize from "./Customize.svelte";
  import { browse, connect, eden, invoke, openLink, showBrowser, sunState, working, writeAgain } from "./eden.svelte";
  import Folders from "./Folders.svelte";
  import Icon from "./Icon.svelte";
  import { WINDOW } from "./icons";
  import Island from "./Island.svelte";
  import Keys from "./Keys.svelte";
  import { loadLists, tabs } from "./lists.svelte";
  import Local from "./Local.svelte";
  import Memory from "./Memory.svelte";
  import Message from "./Message.svelte";
  import Notes from "./Notes.svelte";
  import Reminders from "./Reminders.svelte";
  import Settings from "./Settings.svelte";
  import SettingsTabs, { settings } from "./SettingsTabs.svelte";
  import Sidebar from "./Sidebar.svelte";
  import Sources from "./Sources.svelte";
  import Sun, { remember } from "./Sun.svelte";
  import Voice from "./Voice.svelte";
  import Waiting from "./Waiting.svelte";
  import Welcome from "./Welcome.svelte";
  import Working from "./Working.svelte";

  let menu = $state(false);
  let thread = $state<HTMLElement>();
  let following = true;

  const empty = $derived(!eden.ask && !eden.messages.length && eden.answer === null && !eden.notice);
  const home = $derived(eden.view === "chat" && empty);
  const hour = new Date().getHours();
  const greeting = $derived.by(() => {
    const [words, end] = hour < 5 ? ["Up late", "?"] : [hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening", "."];
    return eden.choices?.name ? `${words}, ${eden.choices.name}${end}` : words + end;
  });
  const sorted = $derived(eden.chatFolders.find((folder) => folder.id === eden.folder)?.name);

  onMount(() => {
    connect();
    loadLists();
  });

  // The sun moves between the home view and the island.
  $effect.pre(() => {
    void [home, eden.view === "welcome"];
    untrack(remember);
  });

  // Keep the newest text in view, unless the user has scrolled up to read.
  $effect(() => {
    void [eden.messages.length, eden.answer, eden.acts.length, eden.step, eden.notice, eden.ask?.id];
    tick().then(() => following && thread?.scrollTo(0, thread.scrollHeight));
  });
  $effect(() => {
    void eden.id;
    following = eden.jump === null;
  });

  function onscroll() {
    if (thread) following = thread.scrollHeight - thread.scrollTop - thread.clientHeight < 60;
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || event.defaultPrevented || event.isComposing || eden.view !== "chat") return;
    if (eden.edit) eden.edit = null;
    else if (working() || eden.look === "listening") invoke("stop");
  }

  const canBrowse = $derived(!eden.choices?.plugins_off.includes("browser"));

  // Links never open in Eden itself. Those in a chat open beside it, and with
  // Ctrl or the middle button in the user's own browser.
  function onclick(event: MouseEvent) {
    const link = (event.target as Element).closest("a");
    if (!link) return;
    event.preventDefault();
    if (eden.view === "chat" && canBrowse && !event.ctrlKey && event.button === 0) browse(link.href);
    else openLink(link.href);
  }
</script>

<svelte:document {onclick} onauxclick={onclick} {onkeydown} />

<div class={["app", { menu }]}>
  <Sidebar close={() => (menu = false)} />
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <main class={{ night: home || eden.view === "welcome" }} onpointerdown={() => (menu = false)}>
    <button class="icon burger" aria-label="Show chats" onclick={() => (menu = true)}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 7h16M4 12h16M4 17h16" /></svg>
    </button>
    {#if eden.view === "chat" && canBrowse && !eden.browser}
      <button class="icon browser" aria-label="Open the browser" title="Browser" onclick={showBrowser}><Icon path={WINDOW} /></button>
    {/if}
    {#if !home && eden.view !== "welcome"}<Island />{/if}
    {#if settings.some((s) => s.page === eden.view)}<SettingsTabs />{/if}
    {#if eden.view === "settings"}
      <Settings />
    {:else if eden.view === "keys"}
      <Keys />
    {:else if eden.view === "local"}
      <Local />
    {:else if eden.view === "activity"}
      <Activity />
    {:else if eden.view === "voice"}
      <Voice />
    {:else if eden.view === "folders"}
      <Folders />
    {:else if tabs.some((t) => t.tab === eden.view)}
      <Customize />
    {:else if eden.view === "about"}
      <About />
    {:else if eden.view === "welcome"}
      <Welcome />
    {:else if eden.view === "memory"}
      <Memory />
    {:else if eden.view === "calendar"}
      <Calendar />
    {:else if eden.view === "reminders"}
      <Reminders />
    {:else if eden.view === "notes"}
      <Notes />
    {:else if empty}
      <div class="home">
        <div class="sky"><Sun state={sunState()} level={eden.level} rises /></div>
        <h1 dir="auto">{greeting}</h1>
        {#if !eden.canAnswer}
          <p>I need a free API key before I can answer. <button class="link" onclick={() => (eden.view = "keys")}>Add a key</button></p>
        {:else if eden.look === "muted"}
          <p>I’m muted. Type here, or press Ctrl+Win+Shift+H so I can hear you.</p>
        {:else if eden.look === "problem"}
          <p>{eden.status}</p>
        {:else if sorted}
          <p>This chat will be in your chat folder “{sorted}”.</p>
        {:else}
          <p>Where do we start? Type, or say “Hey Eden”.</p>
        {/if}
        <Composer />
      </div>
    {:else}
      <div class="thread" bind:this={thread} {onscroll}>
        <div class="column">
          {#each eden.messages as message, i (i)}
            <Message {message} last={i === eden.messages.length - 1 && eden.answer === null} found={i === eden.jump} again={message.mine && !eden.ask ? () => writeAgain(i) : undefined} />
          {/each}
          {#if eden.answer || (eden.answer !== null && eden.acts.length)}
            <Message message={{ mine: false, text: eden.answer ?? "", sources: eden.sources, pictures: [], acts: eden.acts }} writing />
          {/if}
          {#if eden.ask}
            {#key eden.ask.id}<Approval id={eden.ask.id} question={eden.ask.question} number={eden.ask.number} />{/key}
          {:else if eden.answer !== null}
            <Working />
          {/if}
          {#if eden.instead}<p class="instead" role="status">{eden.instead}</p>{/if}
          {#if eden.notice}
            <div class="error" role="alert">
              <p>
                {eden.notice.text}
                {#if eden.notice.needsKey}
                  <button class="link" onclick={() => (eden.view = "keys")}>Open API services</button>
                {/if}
              </p>
            </div>
          {/if}
        </div>
      </div>
      <div class="dock">
        <Waiting />
        <Composer />
      </div>
    {/if}
  </main>
  {#if eden.panel && eden.view === "chat"}
    <Sources sources={eden.panel} />
  {:else if eden.browser && eden.view === "chat"}
    <Browser />
  {/if}
</div>

<style>
  .app { display: flex; height: 100%; }
  main { flex: 1; min-width: 0; display: flex; flex-direction: column; position: relative; }
  .burger { display: none; position: absolute; top: 18px; left: 12px; z-index: 1; }
  .browser { position: absolute; top: 18px; right: 16px; z-index: 1; }
  .home { margin: auto; width: min(720px, 100% - 48px); padding: 24px 0 36px; }
  /* The sun rises from behind the edge below it. */
  .sky { overflow: hidden; padding: 12px; margin-bottom: 20px; }
  .sky :global(.sun) { width: min(300px, 40vh); height: min(300px, 40vh); margin: 0 auto; }
  h1 { font-size: 56px; overflow-wrap: anywhere; }
  .home p { font-size: 20px; margin: 8px 0 28px; }
  .thread { flex: 1; overflow-y: auto; }
  .column { width: min(760px, 100% - 48px); margin: 0 auto; padding: 14px 0 20px; }
  .instead { margin: -8px 0 20px; color: var(--eden-muted); }
  .error { margin: 6px 0 20px; }
  .dock { width: min(760px, 100% - 48px); margin: 0 auto; padding-bottom: 20px; }
  @media (max-width: 820px) {
    .burger { display: grid; }
    h1 { font-size: 40px; }
    .app > :global(aside.chats) { display: none; }
    .app.menu > :global(aside.chats) { display: flex; position: absolute; inset: 0 auto 0 0; z-index: 3; }
  }
</style>
