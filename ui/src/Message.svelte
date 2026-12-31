<script lang="ts">
  import { eden, type Message } from "./eden.svelte";
  import { render } from "./markdown";
  import Thoughts from "./Thoughts.svelte";

  let { message, writing = false }: { message: Message; writing?: boolean } = $props();
  let copied = $state(false);

  async function copy() {
    await navigator.clipboard.writeText(message.text);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

{#if message.mine}
  {#if message.pictures.length}
    <div class="pictures">
      {#each message.pictures as picture, i (i)}<img src={picture} alt="Sent by you" />{/each}
    </div>
  {/if}
  <div class="mine" dir="auto">{message.text}</div>
{:else}
  <article class={{ writing }}>
    {#if message.thoughts.length}<Thoughts thoughts={message.thoughts} working={writing && !message.text} />{/if}
    {#if message.text}<div class="text" dir="auto">{@html render(message.text)}</div>{/if}
    {#if !writing}
      <div class="foot">
        {#if message.sources.length}
          <button class="sources" onclick={() => (eden.panel = eden.panel === message.sources ? null : message.sources)}>
            {message.sources.length === 1 ? "1 source" : `${message.sources.length} sources`}
          </button>
        {/if}
        <button class="copy" onclick={copy}>{copied ? "Copied" : "Copy"}</button>
      </div>
    {/if}
  </article>
{/if}

<style>
  .pictures { display: flex; justify-content: flex-end; gap: 8px; margin-bottom: 8px; }
  .pictures img { max-width: min(240px, 45%); max-height: 200px; border-radius: var(--eden-radius-s); }
  .mine, .text {
    width: fit-content;
    max-width: 82%;
    border-radius: var(--eden-radius-m);
    padding: 13px 20px;
    overflow-wrap: anywhere;
  }
  .mine { margin: 0 0 14px auto; background: var(--eden-highlight); white-space: pre-wrap; }
  .text { max-width: 100%; background: var(--eden-surface); }
  article { margin-bottom: 26px; }
  .text :global(:is(p, ul, ol, pre, blockquote, table) + *) { margin-top: 0.75em; }
  .text :global(:is(h1, h2, h3, h4, h5, h6)) { font-size: 18px; font-weight: var(--eden-weight-title); line-height: 1.3; margin: 1.1em 0 0.4em; }
  .text :global(:first-child) { margin-top: 0; }
  .text :global(:is(ul, ol)) { padding-inline-start: 1.4em; }
  .text :global(li + li) { margin-top: 0.3em; }
  .text :global(a) { color: inherit; font-weight: var(--eden-weight-label); text-decoration-color: var(--eden-muted); text-decoration-thickness: 2px; text-underline-offset: 4px; }
  .text :global(code) { font: 0.94em/1.55 "Cascadia Code", Consolas, monospace; background: var(--eden-bg); border-radius: 7px; padding: 0.1em 0.4em; }
  .text :global(pre) { background: var(--eden-bg); border-radius: var(--eden-radius-s); padding: 14px 18px; overflow-x: auto; }
  .text :global(pre code) { background: none; padding: 0; }
  .text :global(blockquote) { border-inline-start: 4px solid var(--eden-accent); padding-inline-start: 16px; }
  .text :global(table) { border-collapse: collapse; display: block; overflow-x: auto; }
  .text :global(:is(th, td)) { border-bottom: 2px solid var(--eden-bg); padding: 7px 18px 7px 0; text-align: start; }
  .text :global(hr) { border: 0; border-top: 2px solid var(--eden-bg); margin: 1.2em 0; }
  .foot { display: flex; align-items: center; gap: 4px; margin: 4px 0 0 8px; }
  .foot button { color: var(--eden-muted); font-weight: var(--eden-weight-label); border-radius: var(--eden-radius-pill); padding: 6px 12px; }
  .foot button:hover { background: var(--eden-surface); }
</style>
