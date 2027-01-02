<script lang="ts">
  // What Eden may only do once the user allows it, in the chat where it stopped.
  import { onMount, tick } from "svelte";
  import Diff from "./Diff.svelte";
  import { invoke, type Question } from "./eden.svelte";
  import Plan from "./Plan.svelte";
  import Sun from "./Sun.svelte";

  let { id, question, number }: { id: number; question: Question; number: number | null } = $props();
  let ready = $state(false);
  let answered = $state(false);
  /** The user is writing what Eden should do instead. */
  let instead = $state<string | null>(null);
  let card: HTMLElement;
  let box = $state<HTMLTextAreaElement>();

  const plan = $derived(question.steps.length > 0);
  // The number of each answer never changes, so that no finger learns a wrong one.
  const answers = $derived([
    { key: "1", label: question.yes, act: () => decide("once") },
    ...(question.always ? [{ key: "2", label: `${question.yes}, and allow ${question.always} for the rest of this chat`, act: () => decide("always") }] : []),
    { key: "3", label: plan ? "Change the plan" : "No, do something else", act: write },
  ]);

  const writes = (element: Element | null) => element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement;

  onMount(() => {
    // The keys should work at once, but not while the user is writing something.
    const now = document.activeElement;
    if (!writes(now) || !(now as HTMLTextAreaElement).value) card.focus({ preventScroll: true });
    card.scrollIntoView({ block: "nearest" });
    // A click or key press that was already on its way must not count as an answer.
    const timer = setTimeout(() => (ready = true), 800);
    return () => clearTimeout(timer);
  });

  function decide(answer: "once" | "always" | "no", key = false) {
    if (!ready || answered) return;
    answered = true;
    invoke("decide", { id, answer, instead: instead ?? "", key });
  }

  async function write() {
    if (!ready || answered) return;
    instead = "";
    await tick();
    box?.focus();
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.repeat || event.ctrlKey || event.altKey || event.metaKey || writes(event.target as Element)) return;
    const answer = answers.find((a) => a.key === event.key);
    if (!answer) return;
    // What may send, pay for or delete something needs a click.
    if (answer.key !== "3" && question.click) return;
    event.preventDefault();
    if (answer.key === "1") decide("once", true);
    else if (answer.key === "2") decide("always", true);
    else write();
  }

  function inBox(event: KeyboardEvent) {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      decide("no", true);
    } else if (event.key === "Escape") {
      event.stopPropagation();
      instead = null;
      card.focus();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="ask" bind:this={card} role="alertdialog" tabindex="-1" aria-labelledby="ask-title" aria-describedby="ask-note">
  <div class="head"><Sun state="waiting" /><h2 id="ask-title">{question.title}</h2></div>
  {#if plan}
    <div class="detail"><Plan steps={question.steps} /></div>
  {:else if question.diff}
    <div class="detail"><Diff text={question.detail} /></div>
  {:else if question.detail}
    <p class="detail" dir="auto">{question.detail}</p>
  {/if}
  <p id="ask-note">{question.note}{question.click ? " Only a click counts here." : ""}</p>
  {#if number !== null}<p class="say">You can also say <strong>“Allow {number}”</strong></p>{/if}
  {#if instead === null}
    <div class="answers">
      {#each answers as answer, i (answer.key)}
        <button class={{ first: i === 0 }} disabled={!ready || answered} onclick={answer.act}>
          {#if !question.click || answer.key === "3"}<kbd>{answer.key}</kbd>{/if}<span>{answer.label}</span>
        </button>
      {/each}
    </div>
  {:else}
    <form onsubmit={(event) => { event.preventDefault(); decide("no"); }}>
      <textarea bind:this={box} bind:value={instead} rows="1" dir="auto" maxlength="2000" aria-label="What Eden should do instead" placeholder="What should I do instead? You can leave this empty." onkeydown={inBox}></textarea>
      <button class="first" disabled={answered}>{instead.trim() ? "Send" : "Don’t allow"}</button>
      <button type="button" onclick={() => (instead = null)}>Back</button>
    </form>
  {/if}
</div>

<style>
  .ask {
    --eden-muted: var(--eden-color-sun);
    --eden-highlight: var(--eden-color-honey);
    margin: 4px 0 20px;
    padding: 16px 22px 20px;
    border-radius: var(--eden-radius-m);
    background: var(--panel);
    color: var(--eden-color-light);
    outline: 0;
  }
  .head { display: flex; align-items: center; gap: 14px; margin-left: -4px; }
  h2 { min-width: 0; overflow-wrap: anywhere; }
  p { margin-top: 10px; }
  .detail {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    max-height: 38vh;
    overflow-y: auto;
    margin-top: 12px;
    padding: 12px 16px;
    border-radius: var(--eden-radius-s);
    background: var(--on-panel);
  }
  div.detail { white-space: normal; }
  .say strong { color: var(--eden-color-sun); font-size: 20px; white-space: nowrap; }
  .answers { display: grid; gap: 6px; margin-top: 16px; }
  button { display: flex; align-items: center; gap: 12px; min-height: 44px; padding: 8px 18px 8px 12px; border-radius: 22px; text-align: start; line-height: 1.4; background: var(--on-panel); font-weight: var(--eden-weight-label); transition: background var(--eden-fast), color var(--eden-fast); }
  button:not(:has(kbd)) { padding-left: 18px; }
  button:hover:not(:disabled), .first { background: var(--eden-color-gold); color: var(--eden-color-night); }
  .first:hover:not(:disabled) { background: var(--eden-color-sun); }
  button:disabled { opacity: 0.5; }
  kbd { flex: none; display: grid; place-items: center; width: 26px; height: 26px; border: 2px solid currentColor; border-radius: 8px; font: var(--eden-weight-title) 14px/1 var(--eden-font); }
  form { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px; margin-top: 16px; }
  textarea { flex: 1 1 260px; min-height: 44px; max-height: 24vh; resize: none; field-sizing: content; border: 0; border-radius: 22px; padding: 9px 18px; line-height: 26px; background: var(--on-panel); }
  textarea::placeholder { color: var(--eden-color-sand); opacity: 1; }
  :focus-visible { outline-color: var(--eden-color-light); }
</style>
