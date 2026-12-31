<script lang="ts">
  // Finds a chat by the words in it, on this computer and without a request.
  import { invoke, openChat, type Hit } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { CROSS, SEARCH } from "./icons";

  let { words = $bindable(""), close }: { words: string; close: () => void } = $props();
  let box: HTMLInputElement;
  /** `null` until the first answer is there. */
  let hits = $state<Hit[] | null>(null);
  let timer = 0;
  const asked = $derived(words.trim());

  $effect(() => {
    const now = asked;
    clearTimeout(timer);
    if (!now) {
      hits = null;
      return;
    }
    timer = window.setTimeout(async () => {
      const found = await invoke<Hit[]>("search_chats", { words: now });
      // Only the answer to what is in the box now counts.
      if (now === asked) hits = found;
    }, 120);
  });

  /** The text in pieces, with those that were searched for marked. */
  function marked(text: string) {
    const all = asked.split(/\s+/).map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    return text.split(new RegExp(`(${all.join("|")})`, "gi")).map((part, i) => ({ part, found: i % 2 === 1 }));
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key !== "Escape" || !words) return;
    event.stopPropagation();
    words = "";
    box.focus();
  }
</script>

{#snippet text(all: string)}{#each marked(all) as { part, found }, i (i)}{#if found}<mark>{part}</mark>{:else}{part}{/if}{/each}{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class={["search", { asked }]} {onkeydown}>
  <div class="box">
    <Icon path={SEARCH} />
    <input bind:this={box} type="text" bind:value={words} maxlength="100" dir="auto" autocomplete="off" spellcheck="false" placeholder="Search chats" aria-label="Search chats" />
    {#if words}<button aria-label="End the search" title="End the search" onclick={() => { words = ""; box.focus(); }}><Icon path={CROSS} /></button>{/if}
  </div>
  {#if asked}
    <p class="count" role="status">{hits === null ? "" : hits.length === 0 ? "No chat has all of these words." : hits.length === 1 ? "Found in 1 chat" : `Found in ${hits.length} chats`}</p>
    <ul>
      {#each hits ?? [] as hit (hit.chat)}
        <li>
          <button onclick={() => { openChat(hit.chat, hit.message); close(); }}>
            <strong dir="auto">{@render text(hit.title)}</strong>
            {#if hit.text}<span dir="auto">{@render text(hit.text)}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .search { flex: none; display: flex; flex-direction: column; margin-top: 6px; min-height: 0; }
  .asked { flex: 1 1 0; min-height: 110px; }
  .box { display: flex; align-items: center; gap: 12px; flex: none; min-height: 38px; padding: 0 4px 0 14px; border-radius: 14px; }
  .box:is(:hover, :focus-within), .asked .box { background: var(--eden-surface); }
  .box:has(input:focus-visible) { outline: 3px solid var(--eden-focus); outline-offset: -3px; }
  .box :global(svg) { width: 21px; height: 21px; flex: none; }
  input { flex: 1; min-height: 38px; padding: 0; background: none; outline: 0; }
  input::placeholder { color: var(--eden-text); }
  .box button { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 12px; }
  .count { color: var(--eden-muted); padding: 10px 14px 4px; min-height: 38px; }
  ul { list-style: none; padding: 0; overflow-y: auto; margin-bottom: 10px; }
  li button { display: block; width: 100%; padding: 8px 14px; border-radius: 14px; text-align: start; overflow-wrap: anywhere; }
  li button:hover { background: var(--eden-surface); }
  li :is(strong, span) { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 1; line-clamp: 1; overflow: hidden; }
  li span { -webkit-line-clamp: 3; line-clamp: 3; line-height: 1.4; font-size: 15px; }
  mark { background: none; color: var(--eden-accent); font-weight: var(--eden-weight-label); }
  button:focus-visible { outline-offset: -3px; }
</style>
