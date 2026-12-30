<script lang="ts">
  import { onMount, tick } from "svelte";
  import About from "./About.svelte";
  import Activity from "./Activity.svelte";
  import Approval from "./Approval.svelte";
  import Composer from "./Composer.svelte";
  import { connect, eden, openLink } from "./eden.svelte";
  import Keys from "./Keys.svelte";
  import Memory from "./Memory.svelte";
  import Message from "./Message.svelte";
  import Orb from "./Orb.svelte";
  import Reminders from "./Reminders.svelte";
  import Sidebar from "./Sidebar.svelte";
  import Sources from "./Sources.svelte";
  import Welcome from "./Welcome.svelte";

  let menu = $state(false);
  let thread = $state<HTMLElement>();
  let following = true;

  const empty = $derived(!eden.ask && !eden.messages.length && eden.answer === null && !eden.notice);
  const hour = new Date().getHours();
  const greeting = hour < 5 ? "Up late?" : hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening";

  onMount(connect);

  // Keep the newest text in view, unless the user has scrolled up to read.
  $effect(() => {
    void [eden.messages.length, eden.answer, eden.step, eden.notice];
    tick().then(() => following && thread?.scrollTo(0, thread.scrollHeight));
  });
  $effect(() => {
    void eden.id;
    following = true;
  });

  function onscroll() {
    if (thread) following = thread.scrollHeight - thread.scrollTop - thread.clientHeight < 60;
  }

  // Links open in the user's browser, never inside Eden.
  function onclick(event: MouseEvent) {
    const link = (event.target as Element).closest("a");
    if (!link) return;
    event.preventDefault();
    openLink(link.href);
  }
</script>

<svelte:document {onclick} onauxclick={onclick} />

<div class={["app", { menu }]}>
  <Sidebar close={() => (menu = false)} />
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <main onpointerdown={() => (menu = false)}>
    <button class="icon burger" aria-label="Show chats" onclick={() => (menu = true)}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M4 7h16M4 12h16M4 17h16" /></svg>
    </button>
    {#if eden.view === "keys"}
      <Keys />
    {:else if eden.view === "activity"}
      <Activity />
    {:else if eden.view === "about"}
      <About />
    {:else if eden.view === "welcome"}
      <Welcome />
    {:else if eden.view === "memory"}
      <Memory />
    {:else if eden.view === "reminders"}
      <Reminders />
    {:else if empty}
      <div class="empty">
        <Orb look={eden.look} size={76} />
        <h1>{greeting}</h1>
        <Composer />
        {#if eden.canAnswer}
          <p>Type here, or say “Hey Eden”.</p>
        {:else}
          <p>Eden needs a free API key before it can answer. <button class="link" onclick={() => (eden.view = "keys")}>Add a key</button></p>
        {/if}
      </div>
    {:else}
      <div class="thread" bind:this={thread} {onscroll}>
        <div class="column">
          {#each eden.messages as message, i (i)}
            <Message {message} />
          {/each}
          {#if eden.answer !== null}
            {#if eden.answer}
              <Message message={{ mine: false, text: eden.answer, sources: [] }} writing />
            {/if}
            <div class="working" role="status">
              <Orb look={eden.look} />
              {#if eden.ask}Waiting for your answer{:else if eden.step}{eden.step}{:else if !eden.answer}Thinking{/if}
            </div>
          {/if}
          {#if eden.notice}
            <div class="notice" role="alert">
              {eden.notice.text}
              {#if eden.notice.needsKey}
                <button class="link" onclick={() => (eden.view = "keys")}>Open API keys</button>
              {/if}
            </div>
          {/if}
        </div>
      </div>
      <div class="dock">
        {#if eden.ask}
          {#key eden.ask.id}<Approval id={eden.ask.id} question={eden.ask.question} />{/key}
        {/if}
        <Composer />
      </div>
    {/if}
  </main>
  {#if eden.panel && eden.view === "chat"}
    <Sources sources={eden.panel} />
  {/if}
</div>

<style>
  .app { display: flex; height: 100%; }
  main { flex: 1; min-width: 0; display: flex; flex-direction: column; position: relative; }
  .burger { display: none; position: absolute; top: 10px; left: 10px; z-index: 1; }
  .empty {
    margin: auto;
    width: min(680px, 100% - 40px);
    padding-bottom: 9vh;
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  h1 { font: 400 40px/1.15 var(--serif); letter-spacing: -0.015em; margin: 26px 0 28px; }
  .empty p { color: var(--soft); margin-top: 16px; }
  .thread { flex: 1; overflow-y: auto; }
  .column { width: min(720px, 100% - 40px); margin: 0 auto; padding: 36px 0 20px; }
  .working { display: flex; align-items: center; gap: 12px; color: var(--soft); min-height: 30px; }
  .notice {
    border-left: 3px solid var(--gold);
    padding: 4px 0 4px 14px;
    margin: 6px 0 20px;
  }
  .dock { width: min(740px, 100% - 32px); margin: 0 auto; padding-bottom: 18px; }
  @media (max-width: 760px) {
    .burger { display: grid; }
    .column { padding-top: 54px; }
    .app > :global(aside.chats) { display: none; }
    .app.menu > :global(aside.chats) { display: flex; position: absolute; inset: 0 auto 0 0; z-index: 3; box-shadow: 0 0 40px #0006; }
  }
</style>
