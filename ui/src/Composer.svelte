<script lang="ts">
  import { onMount } from "svelte";
  import { eden, invoke } from "./eden.svelte";

  let text = $state("");
  let box = $state<HTMLTextAreaElement>();
  const busy = $derived(eden.look === "thinking" || eden.look === "speaking");
  const listening = $derived(eden.look === "listening");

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

  function toggleAloud() {
    eden.aloud = !eden.aloud;
    localStorage.setItem("aloud", eden.aloud ? "yes" : "no");
  }
</script>

<form class="composer" onsubmit={(e) => { e.preventDefault(); send(); }}>
  <textarea bind:this={box} bind:value={text} {onkeydown} rows="1" aria-label="Message to Eden" placeholder={listening ? "Listening…" : "Ask Eden anything"}></textarea>
  <div class="row">
    <button type="button" class={["aloud", { on: eden.aloud }]} aria-pressed={eden.aloud} title="Also speak the answers to typed messages" onclick={toggleAloud}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 10v4h3l5 4V6L7 10zM16 9.5a4 4 0 0 1 0 5M18.5 7a8 8 0 0 1 0 10" /></svg>
      Read aloud
    </button>
    <span class="space"></span>
    <button type="button" class={["icon", { listening }]} disabled={eden.look === "muted"} aria-label={eden.look === "muted" ? "The microphone is muted" : "Talk to Eden"} title={eden.look === "muted" ? "The microphone is muted" : "Talk to Eden"} onclick={() => invoke(listening ? "stop" : "talk")}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><rect x="9" y="3.5" width="6" height="11" rx="3" /><path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v2.5" /></svg>
    </button>
    {#if busy && !text.trim()}
      <button type="button" class="gold send" aria-label="Stop" title="Stop" onclick={() => invoke("stop")}>
        <svg viewBox="0 0 24 24" fill="currentColor"><rect x="7" y="7" width="10" height="10" rx="1.5" /></svg>
      </button>
    {:else}
      <button class="gold send" disabled={!text.trim()} aria-label="Send" title="Send">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19V5M6 11l6-6 6 6" /></svg>
      </button>
    {/if}
  </div>
</form>

<style>
  .composer {
    width: 100%;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 20px;
    padding: 14px 12px 10px 18px;
    box-shadow: 0 2px 14px light-dark(#7a5a0812, #0004);
  }
  .composer:focus-within { border-color: var(--gold); }
  textarea {
    display: block;
    width: 100%;
    border: 0;
    outline: 0;
    resize: none;
    background: none;
    font-size: 16px;
    field-sizing: content;
    min-height: 28px;
    max-height: 34vh;
  }
  textarea::placeholder { color: var(--soft); }
  .row { display: flex; align-items: center; gap: 6px; margin-top: 10px; }
  .space { flex: 1; }
  .aloud { display: flex; align-items: center; gap: 7px; color: var(--soft); border-radius: 9px; padding: 6px 10px; margin-left: -9px; font-size: 13.5px; }
  .aloud:hover { background: var(--hover); }
  .aloud.on { color: var(--gold-text); background: var(--mine); }
  svg { width: 19px; height: 19px; }
  .icon.listening { color: var(--on-gold); background: var(--gold); }
  .send { display: grid; place-items: center; width: 36px; height: 36px; padding: 0; border-radius: 50%; }
</style>
