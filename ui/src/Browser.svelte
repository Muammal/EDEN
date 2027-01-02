<script lang="ts">
  // The browser beside the chat. The page itself is drawn by another program
  // over the empty room in here, so it has to be told where that is.
  import { untrack } from "svelte";
  import { browse, eden, invoke, openLink } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { AGAIN, BIN, CROSS, DOTS, LEFT, OPEN, RIGHT, SEARCH } from "./icons";
  import Menu from "./Menu.svelte";

  const now = $derived(eden.browsing);
  let typed = $state("");
  let typing = $state(false);
  let problem = $state("");
  let box = $state<HTMLInputElement>();
  let room: HTMLElement;
  let menu: Menu;
  let share = $state(Number(localStorage.getItem("browser")) || 0.5);

  $effect(() => {
    const url = now.url;
    if (!untrack(() => typing)) typed = url;
  });
  $effect(() => localStorage.setItem("browser", String(share)));
  $effect(() => {
    if (!untrack(() => now.url)) box?.focus();
  });

  /** Something of Eden's own lies over the page, such as a menu. */
  function covered(here: DOMRect) {
    const over = document.querySelectorAll(":popover-open, dialog[open], .app.menu > aside.chats");
    return [...over].some((thing) => {
      const there = thing.getBoundingClientRect();
      return there.left < here.right && there.right > here.left && there.top < here.bottom && there.bottom > here.top;
    });
  }

  let last = "";
  function place() {
    const here = room.getBoundingClientRect();
    const scale = devicePixelRatio;
    const at = {
      x: Math.round(here.left * scale),
      y: Math.round(here.top * scale),
      width: Math.round(here.width * scale),
      height: Math.round(here.height * scale),
      visible: here.width > 0 && !covered(here),
    };
    if (JSON.stringify(at) === last) return;
    last = JSON.stringify(at);
    invoke("place_browser", at);
  }

  $effect(() => {
    const sizes = new ResizeObserver(place);
    sizes.observe(room);
    sizes.observe(document.body);
    // Menus open and close. For everything else, now and then is enough.
    document.addEventListener("toggle", place, true);
    const now = setInterval(place, 300);
    return () => {
      sizes.disconnect();
      document.removeEventListener("toggle", place, true);
      clearInterval(now);
      invoke("place_browser", { x: 0, y: 0, width: 900, height: 700, visible: false });
    };
  });

  async function go(event: SubmitEvent) {
    event.preventDefault();
    problem = "";
    box?.blur();
    try {
      await browse(typed);
    } catch (why) {
      problem = `${why}.`;
    }
  }
  const act = (what: string) => invoke("browser_do", { what });
  function close() {
    eden.browser = false;
    act("close");
  }

  const set = (at: number) => (share = Math.min(0.7, Math.max(0.3, at)));
  function drag(event: PointerEvent) {
    const bar = event.currentTarget as HTMLElement;
    if (!bar.hasPointerCapture(event.pointerId)) return;
    const here = bar.closest(".beside")!;
    const left = here.previousElementSibling!.getBoundingClientRect().left;
    const right = here.getBoundingClientRect().right;
    set((right - event.clientX) / (right - left));
  }
  function nudge(event: KeyboardEvent) {
    const step = { ArrowLeft: 0.04, ArrowRight: -0.04 }[event.key];
    if (!step) return;
    event.preventDefault();
    set(share + step);
  }
</script>

<section class="beside" aria-label="Browser" style:flex-grow={share / (1 - share)}>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="divider" role="separator" aria-orientation="vertical" aria-label="Width of the browser" aria-valuenow={Math.round(share * 100)} aria-valuemin="30" aria-valuemax="70" tabindex="0" onpointerdown={(event) => event.currentTarget.setPointerCapture(event.pointerId)} onpointermove={drag} onkeydown={nudge}></div>
  <header>
    <div class="bar">
      <button class="icon" aria-label="Back" title="Back" disabled={!now.back} onclick={() => act("back")}><Icon path={LEFT} /></button>
      <button class="icon" aria-label="Forward" title="Forward" disabled={!now.forward} onclick={() => act("forward")}><Icon path={RIGHT} /></button>
      <button class="icon" aria-label="Load again" title="Load again" disabled={!now.url} onclick={() => act("reload")}><Icon path={AGAIN} /></button>
      <form onsubmit={go}>
        <input bind:this={box} bind:value={typed} type="text" aria-label="Address, or words to search for" placeholder="Address or search" autocomplete="off" spellcheck="false" onfocus={() => { typing = true; box?.select(); }} onblur={() => (typing = false)} onkeydown={(event) => { if (event.key === "Escape") { event.stopPropagation(); typed = now.url; box?.blur(); } }} />
      </form>
      <button class="icon" aria-label="More" title="More" onclick={(event) => { const by = event.currentTarget; const at = by.getBoundingClientRect(); menu.open(at.right - 256, at.bottom + 4, by); }}><Icon path={DOTS} /></button>
      <button class="icon" aria-label="Close the browser" title="Close" onclick={close}><Icon path={CROSS} /></button>
    </div>
    <div class="access" role="radiogroup" aria-label="What Eden may do here">
      {#each [{ full: false, name: "Ask me first" }, { full: true, name: "Full access" }] as way (way.full)}
        <label class={{ chosen: now.full === way.full }}><input type="radio" name="access" checked={now.full === way.full} onchange={() => invoke("browser_access", { full: way.full })} />{way.name}</label>
      {/each}
      <span>
        {#if now.working}
          Eden is using this page. <button class="link" onclick={() => invoke("stop")}>Stop</button>
        {:else if now.full}
          Eden clicks and types without asking. Paying, sending and deleting still need your click.
        {:else}
          Eden asks before it reads or uses a page.
        {/if}
      </span>
    </div>
    <div class={["loading", { on: now.loading }]} role="status" aria-label={now.loading ? "Loading" : undefined}></div>
  </header>
  {#if problem}<p class="error" role="alert">{problem}</p>{/if}
  <div class={["room", { working: now.working }]}>
    <div class="page" bind:this={room}>
      {#if !now.url}
        <div class="start">
          <Icon path={SEARCH} />
          <p>Type an address or a few words above, or tell Eden what to open.</p>
        </div>
      {/if}
    </div>
  </div>
</section>

<Menu bind:this={menu} label="More for this page" wide>
  <button role="menuitem" disabled={!now.url} onclick={() => { menu.close(); openLink(now.url); }}><Icon path={OPEN} />Open in my own browser</button>
  <button role="menuitem" disabled={!now.url} onclick={() => { menu.close(); act("clear"); }}><Icon path={BIN} />Clear history and sign-ins</button>
</Menu>

<style>
  .beside { position: relative; flex: 1 1 0; min-width: 340px; display: flex; flex-direction: column; border-left: 2px solid var(--line); background: var(--eden-bg); }
  .divider { position: absolute; inset: 0 auto 0 -7px; width: 12px; z-index: 1; cursor: col-resize; touch-action: none; }
  .divider::after { content: ""; position: absolute; inset: 0 5px; }
  .divider:is(:hover, :active, :focus-visible)::after { background: var(--eden-accent); }
  .divider:focus-visible { outline: none; }
  header { padding: 10px 10px 0; }
  .bar { display: flex; align-items: center; gap: 2px; }
  .bar .icon { width: 38px; height: 38px; }
  .bar .icon:disabled { opacity: 0.35; }
  form { flex: 1; min-width: 0; margin: 0 4px; }
  form input { width: 100%; min-height: 40px; border-radius: var(--eden-radius-pill); text-overflow: ellipsis; }
  .access { display: flex; align-items: center; flex-wrap: wrap; gap: 4px; margin: 8px 4px 10px; }
  .access label { position: relative; display: flex; align-items: center; min-height: 32px; padding: 0 14px; border-radius: var(--eden-radius-pill); background: var(--button); cursor: pointer; }
  .access label:hover { outline: 2px solid var(--picked); outline-offset: -2px; }
  .access .chosen { background: var(--picked); color: var(--on-picked); font-weight: var(--eden-weight-label); }
  .access label:has(:focus-visible) { outline: 3px solid var(--eden-focus); outline-offset: 2px; }
  .access input { position: absolute; inset: 0; min-height: 0; opacity: 0; cursor: pointer; }
  .access span { flex: 1 1 220px; margin-left: 8px; color: var(--eden-muted); line-height: 1.35; }
  .loading { height: 3px; margin: 0 -10px; overflow: hidden; }
  .loading.on { background: linear-gradient(90deg, transparent, var(--eden-accent), transparent) 0 / 40% 100% no-repeat var(--line); animation: along 1.1s linear infinite; }
  @keyframes along { from { background-position: -70% 0; } to { background-position: 170% 0; } }
  .error { margin: 8px 14px; }
  .room { flex: 1; min-height: 0; display: flex; border: 0 solid var(--eden-accent); }
  /* While Eden is at work here, the page has a gold frame. */
  .room.working { border-width: 4px; }
  .page { flex: 1; min-width: 0; display: grid; place-items: center; background: var(--eden-surface); }
  .start { display: grid; justify-items: center; gap: 12px; max-width: 30ch; padding: 24px; text-align: center; color: var(--eden-muted); }
  .start :global(svg) { width: 34px; height: 34px; }
  @media (max-width: 820px) { .beside { position: absolute; inset: 0; z-index: 2; border: 0; } .divider { display: none; } }
  @media (prefers-reduced-motion: reduce) { .loading.on { animation: none; background: var(--eden-accent); } }
</style>
