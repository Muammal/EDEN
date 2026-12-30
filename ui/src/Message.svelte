<script lang="ts">
  import { eden, type Message } from "./eden.svelte";
  import { render } from "./markdown";

  let { message, writing = false }: { message: Message; writing?: boolean } = $props();
  let copied = $state(false);

  async function copy() {
    await navigator.clipboard.writeText(message.text);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

{#if message.mine}
  <div class="mine">{message.text}</div>
{:else}
  <article class={{ writing }}>
    <div class="text">{@html render(message.text)}</div>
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
  .mine {
    width: fit-content;
    max-width: 82%;
    margin: 0 0 24px auto;
    background: var(--mine);
    border-radius: 16px 16px 4px 16px;
    padding: 10px 15px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  article { margin-bottom: 30px; }
  article.writing { margin-bottom: 12px; }
  .text { font: 400 17px/1.62 var(--serif); overflow-wrap: anywhere; }
  .text :global(:is(p, ul, ol, pre, blockquote, table) + *) { margin-top: 0.75em; }
  .text :global(:is(h1, h2, h3, h4, h5, h6)) { font-size: 1.12em; font-weight: 600; line-height: 1.3; margin: 1.1em 0 0.4em; }
  .text :global(:first-child) { margin-top: 0; }
  .text :global(:is(ul, ol)) { padding-left: 1.4em; }
  .text :global(li + li) { margin-top: 0.3em; }
  .text :global(a) { color: var(--gold-text); text-underline-offset: 3px; }
  .text :global(code) { font: 0.84em/1.55 "Cascadia Code", Consolas, monospace; background: var(--side); border-radius: 5px; padding: 0.12em 0.35em; }
  .text :global(pre) { background: var(--side); border: 1px solid var(--line); border-radius: 10px; padding: 13px 15px; overflow-x: auto; }
  .text :global(pre code) { background: none; padding: 0; }
  .text :global(blockquote) { border-left: 3px solid var(--line); padding-left: 14px; color: var(--soft); }
  .text :global(table) { border-collapse: collapse; display: block; overflow-x: auto; font: 14.5px/1.5 var(--sans); }
  .text :global(:is(th, td)) { border-bottom: 1px solid var(--line); padding: 6px 14px 6px 0; text-align: left; }
  .text :global(hr) { border: 0; border-top: 1px solid var(--line); margin: 1.2em 0; }
  .foot { display: flex; align-items: center; gap: 6px; margin-top: 8px; font-size: 13px; }
  .sources { background: var(--mine); color: var(--gold-text); font-weight: 600; border-radius: 99px; padding: 4px 13px; }
  .sources:hover { background: var(--hover); }
  .copy { color: var(--soft); padding: 4px 8px; border-radius: 7px; margin-left: -8px; }
  .sources + .copy { margin-left: 0; }
  .copy:hover { color: var(--ink); background: var(--hover); }
</style>
