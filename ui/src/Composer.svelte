<script lang="ts">
  import { onMount } from "svelte";
  import { eden, invoke } from "./eden.svelte";

  let text = $state("");
  let box = $state<HTMLTextAreaElement>();
  const busy = $derived(["thinking", "asking", "speaking"].includes(eden.look));
  const listening = $derived(eden.look === "listening");
  // One button: it sends what is written, stops Eden, or lets you talk.
  const act = $derived(text.trim() ? "Send" : busy || listening ? "Stop" : eden.look === "muted" ? "The microphone is muted" : "Talk to Eden");

  onMount(() => box?.focus());

  function send() {
    if (!text.trim()) return;
    invoke("send", { text, aloud: eden.aloud });
    text = "";
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      send();
    }
  }

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (text.trim()) send();
    else invoke(act === "Stop" ? "stop" : "talk");
  }

  function toggleAloud() {
    eden.aloud = !eden.aloud;
    localStorage.setItem("aloud", eden.aloud ? "yes" : "no");
  }
</script>

<form class="composer" {onsubmit}>
  <textarea bind:this={box} bind:value={text} {onkeydown} rows="1" dir="auto" aria-label="Message to Eden" placeholder={listening ? "Listening" : "Ask anything"}></textarea>
  <button type="button" class={["icon", "aloud", { on: eden.aloud }]} aria-pressed={eden.aloud} aria-label="Read answers aloud" title={eden.aloud ? "Typed messages are answered aloud" : "Typed messages are answered in writing only"} onclick={toggleAloud}>
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 10v4h3l5 4V6L7 10z" fill="currentColor" />{#if eden.aloud}<path d="M16 9.5a4 4 0 0 1 0 5M18.5 7a8 8 0 0 1 0 10" />{:else}<path d="m16.5 9.5 5 5M21.5 9.5l-5 5" />{/if}</svg>
  </button>
  <button class="act" disabled={act === "The microphone is muted"} aria-label={act} title={act}>
    {#if act === "Send"}
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19V5M6 11l6-6 6 6" /></svg>
    {:else if act === "Stop"}
      <svg viewBox="0 0 24 24" fill="currentColor"><rect x="6.5" y="6.5" width="11" height="11" rx="3" /></svg>
    {:else}
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round"><path d="M6 9.5v5M12 6v12M18 9.5v5" /></svg>
    {/if}
  </button>
</form>

<style>
  .composer {
    width: 100%;
    display: flex;
    align-items: flex-end;
    gap: 6px;
    padding: 8px 8px 8px 24px;
    border-radius: 32px;
    background: light-dark(var(--eden-color-night), var(--eden-color-charcoal));
    color: var(--eden-color-light);
  }
  .composer:focus-within { outline: 2px solid light-dark(transparent, var(--eden-color-honey)); }
  textarea {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    resize: none;
    background: none;
    padding: 10px 0;
    font-size: 18px;
    line-height: 1.5;
    field-sizing: content;
    min-height: 47px;
    max-height: 34vh;
    scrollbar-color: var(--eden-color-honey) transparent;
  }
  textarea::placeholder { color: var(--eden-color-sand); opacity: 1; }
  .icon { width: 48px; height: 48px; }
  .icon:hover:not(:disabled) { background: light-dark(var(--eden-color-charcoal), var(--eden-color-night)); }
  .on { color: var(--eden-color-sun); }
  .act {
    flex: none;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: var(--eden-color-gold);
    color: var(--eden-color-night);
    transition: background var(--eden-fast);
  }
  .act:hover:not(:disabled) { background: var(--eden-color-sun); }
  .act:disabled { opacity: 0.45; }
  .act svg { width: 26px; height: 26px; }
  button:focus-visible { outline-color: var(--eden-color-light); outline-offset: 0; }
</style>
