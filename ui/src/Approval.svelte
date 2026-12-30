<script lang="ts">
  import { onMount } from "svelte";
  import { invoke, type Question } from "./eden.svelte";

  let { id, question }: { id: number; question: Question } = $props();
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
  <h2 id="ask-title">{question.title}</h2>
  {#if question.detail}<p class="detail">{question.detail}</p>{/if}
  <p class="note" id="ask-note">{question.note}</p>
  <div class="row">
    <button class="gold" disabled={!ready || answered} onclick={() => decide(true)}>{question.yes}</button>
    <button class="no" disabled={!ready || answered} onclick={() => decide(false)}>Don’t allow</button>
  </div>
</div>

<style>
  .ask {
    background: var(--card);
    border: 1.5px solid var(--gold);
    border-radius: 16px;
    padding: 18px 20px;
    margin-bottom: 12px;
  }
  h2 { font: 500 20px/1.3 var(--serif); overflow-wrap: anywhere; }
  .detail { margin-top: 8px; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 24vh; overflow-y: auto; }
  .note { margin-top: 8px; color: var(--soft); font-size: 13.5px; }
  .row { display: flex; gap: 8px; margin-top: 16px; }
  .no { border: 1px solid var(--line); border-radius: 9px; padding: 8px 16px; }
  .no:hover:not(:disabled) { background: var(--hover); }
  .no:disabled { opacity: 0.45; }
</style>
