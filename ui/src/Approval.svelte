<script lang="ts">
  import { onMount } from "svelte";
  import { invoke, type Question } from "./eden.svelte";
  import Sun from "./Sun.svelte";

  let { id, question, number }: { id: number; question: Question; number: number | null } = $props();
  let ready = $state(false);
  let answered = $state(false);

  // A click or key press that was already on its way must not count as an answer.
  onMount(() => {
    const timer = setTimeout(() => (ready = true), 800);
    return () => clearTimeout(timer);
  });

  function decide(yes: boolean) {
    answered = true;
    invoke("decide", { id, yes });
  }
</script>

<div class="ask" aria-labelledby="ask-title" role="alertdialog" tabindex="-1" aria-describedby="ask-note">
  <div class="head"><Sun state="waiting" /> Needs you</div>
  <h2 id="ask-title">{question.title}</h2>
  {#if question.detail}<p class="detail">{question.detail}</p>{/if}
  <p id="ask-note">{question.note}</p>
  {#if number !== null}<p class="say">Click, or say <strong>“Allow {number}”</strong></p>{/if}
  <div class="buttons">
    <button class="gold" disabled={!ready || answered} onclick={() => decide(true)}>{question.yes}</button>
    <button class="plain" disabled={!ready || answered} onclick={() => decide(false)}>Don’t allow</button>
  </div>
</div>

<style>
  .ask { width: min(540px, 100cqw + 96px); padding: 18px 26px 24px; }
  .head { display: flex; align-items: center; gap: 12px; margin-left: -6px; color: var(--eden-color-sun); }
  h2 { margin-top: 10px; overflow-wrap: anywhere; }
  p { margin-top: 8px; }
  .detail {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 30vh;
    overflow-y: auto;
    padding: 12px 16px;
    border-radius: var(--eden-radius-s);
    background: light-dark(var(--eden-color-charcoal), var(--eden-color-night));
  }
  .say { margin-top: 16px; }
  .say strong { color: var(--eden-color-sun); font-size: 22px; white-space: nowrap; }
  .buttons { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 18px; }
  .plain, .plain:hover:not(:disabled) { background: light-dark(var(--eden-color-charcoal), var(--eden-color-night)); color: var(--eden-color-light); }
  :focus-visible { outline-color: var(--eden-color-light); }
</style>
