<script lang="ts">
  // The steps to an answer, one tab each. While Eden works, the newest is open.
  import type { Thought } from "./eden.svelte";
  import { render } from "./markdown";

  let { thoughts, working = false }: { thoughts: Thought[]; working?: boolean } = $props();
  const id = $props.id();
  let picked = $state<number | null>(null);
  let touched = $state(false);
  const open = $derived(touched ? picked : working ? thoughts.length - 1 : null);

  function pick(i: number) {
    picked = open === i ? null : i;
    touched = true;
  }

  function onkeydown(event: KeyboardEvent) {
    const move = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (!move) return;
    event.preventDefault();
    const tabs = [...(event.currentTarget as Element).querySelectorAll<HTMLElement>("button")];
    const next = (tabs.indexOf(document.activeElement as HTMLElement) + move + tabs.length) % tabs.length;
    tabs[next].focus();
  }
</script>

<section class="thoughts" aria-label="How Eden got there">
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div class="tabs" role="toolbar" aria-label="Steps" {onkeydown}>
    {#each thoughts as thought, i (i)}
      <button class={{ open: open === i }} aria-expanded={open === i} aria-controls="{id}-step" onclick={() => pick(i)}>
        <span class="number">{i + 1}</span>{thought.title}
      </button>
    {/each}
  </div>
  <div id="{id}-step">
    {#if open !== null && thoughts[open]}
      <div class="step text" dir="auto">{@html render(thoughts[open].text)}</div>
    {/if}
  </div>
</section>

<style>
  .thoughts { margin-bottom: 10px; }
  .tabs { display: flex; flex-wrap: wrap; gap: 8px; }
  button {
    display: flex;
    align-items: center;
    gap: 9px;
    min-height: 40px;
    padding: 0 16px 0 7px;
    border-radius: var(--eden-radius-pill);
    background: var(--eden-surface);
    font-weight: var(--eden-weight-label);
    transition: background var(--eden-fast), color var(--eden-fast);
  }
  button:hover, button.open { background: var(--picked); color: var(--on-picked); }
  .number {
    display: grid;
    place-items: center;
    width: 27px;
    height: 27px;
    border-radius: 50%;
    background: var(--eden-color-gold);
    color: var(--eden-color-night);
  }
  .open .number { background: light-dark(var(--eden-color-gold), var(--eden-color-night)); color: light-dark(var(--eden-color-night), var(--eden-color-gold)); }
  .step { margin-top: 10px; padding: 14px 20px; border-radius: var(--eden-radius-m); border: 2px solid var(--line); max-height: 44vh; overflow-y: auto; overflow-wrap: anywhere; }
  .step :global(:is(p, ul, ol, pre, blockquote) + *) { margin-top: 0.7em; }
  .step :global(:is(ul, ol)) { padding-inline-start: 1.4em; }
  .step :global(a) { color: inherit; font-weight: var(--eden-weight-label); text-underline-offset: 4px; }
  .step :global(blockquote) { border-inline-start: 4px solid var(--eden-accent); padding-inline-start: 14px; }
  .step :global(pre) { white-space: pre-wrap; font: 15px/1.5 "Cascadia Code", Consolas, monospace; }
</style>
