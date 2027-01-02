<script lang="ts">
  import { eden, invoke, parts, type Act, type Message } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { PAPER } from "./icons";
  import Log from "./Log.svelte";
  import { render } from "./markdown";

  let { message, writing = false, last = false, found = false, again }: { message: Message; writing?: boolean; last?: boolean; found?: boolean; again?: () => void } = $props();
  let copied = $state(false);
  const sent = $derived(parts(message.text));
  /** The answer in pieces, with what Eden did in between. */
  const pieces = $derived.by(() => {
    const all: { text: string; acts: Act[] }[] = [];
    let from = 0;
    for (const act of message.acts) {
      const text = message.text.slice(from, act.at);
      if (text.trim() || !all.length) all.push({ text, acts: [act] });
      else all[all.length - 1].acts.push(act);
      from = Math.max(from, act.at);
    }
    const rest = message.text.slice(from);
    if (rest.trim()) all.push({ text: rest, acts: [] });
    return all;
  });
  let put = $state<"" | "busy" | "done">("");
  let problem = $state("");

  async function copy() {
    await navigator.clipboard.writeText(message.text);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  /** Replaces what is still selected in the other app. */
  async function putBack() {
    [put, problem] = ["busy", ""];
    try {
      await invoke("put_back", { text: message.text });
      put = "done";
    } catch (why) {
      [put, problem] = ["", `Not put back: ${why}. You can copy it instead.`];
    }
  }

  const show = (element: HTMLElement) => {
    if (found) element.scrollIntoView({ block: "center" });
  };
</script>

{#if message.mine}
  {#if message.pictures.length}
    <div class="pictures">
      {#each message.pictures as picture, i (i)}<img src={picture} alt="Sent by you" />{/each}
    </div>
  {/if}
  {#if sent.files.length}
    <div class="files">{#each sent.files as name, i (i)}<span dir="auto"><Icon path={PAPER} />{name}</span>{/each}</div>
  {/if}
  <div class={["mine", { found }]} {@attach show} dir="auto">{sent.text}</div>
  {#if again}<div class="foot own"><button title="Change this message and go on from here" onclick={again}>Edit</button></div>{/if}
{:else}
  <article class={{ writing }}>
    {#if message.pictures.length}
      <div class="pictures web">
        {#each message.pictures as picture, i (i)}<img src={picture} alt="Found by Eden" />{/each}
      </div>
    {/if}
    {#each pieces as piece, i (i)}
      {#if piece.text.trim()}<div class={["text", { found }]} {@attach show} dir="auto">{@html render(piece.text, message.sources)}</div>{/if}
      {#if piece.acts.length}<Log acts={piece.acts} />{/if}
    {/each}
    {#if !writing && message.text}
      <div class="foot">
        {#if last && eden.draft && message.text}
          <button class="back" disabled={put === "busy"} onclick={putBack}>{put === "done" ? "Put back" : `Put back into ${eden.draft}`}</button>
        {/if}
        {#if message.sources.length}
          <button class="sources" onclick={() => (eden.panel = eden.panel === message.sources ? null : message.sources)}>
            {message.sources.length === 1 ? "1 source" : `${message.sources.length} sources`}
          </button>
        {/if}
        <button class="copy" onclick={copy}>{copied ? "Copied" : "Copy"}</button>
      </div>
      {#if problem}<p class="error" role="alert">{problem}</p>{/if}
      {#if put === "done"}<p class="hint">It took the place of the selected text. Ctrl+Z in {eden.draft ?? "that app"} brings the old one back.</p>{/if}
    {/if}
  </article>
{/if}

<style>
  .files { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-bottom: 8px; }
  .files span { display: flex; align-items: center; gap: 8px; max-width: 100%; padding: 6px 16px 6px 12px; border-radius: var(--eden-radius-pill); background: var(--eden-surface); overflow-wrap: anywhere; }
  .files :global(svg) { width: 20px; height: 20px; flex: none; }
  .pictures { display: flex; justify-content: flex-end; gap: 8px; margin-bottom: 8px; }
  .pictures img { object-fit: cover; max-width: min(240px, 45%); max-height: 200px; border-radius: var(--eden-radius-s); }
  /* They share the width, however many there are. */
  .web { justify-content: flex-start; }
  .web img { flex: 1 1 0; min-width: 0; height: 190px; }
  .mine, .text {
    width: fit-content;
    max-width: 82%;
    border-radius: var(--eden-radius-m);
    padding: 13px 20px;
    overflow-wrap: anywhere;
  }
  .mine { margin: 0 0 14px auto; background: var(--eden-highlight); white-space: pre-wrap; }
  .text { max-width: 100%; margin-bottom: 8px; background: var(--eden-surface); }
  article { margin-bottom: 26px; }
  article.writing { margin-bottom: 14px; }
  .foot.own { justify-content: flex-end; margin: -10px 8px 10px; opacity: 0; transition: opacity var(--eden-fast); }
  .mine:hover + .own, .own:is(:hover, :focus-within) { opacity: 1; }
  @media (hover: none) { .foot.own { opacity: 1; } }
  .text :global(:is(p, ul, ol, pre, blockquote, table) + *) { margin-top: 0.75em; }
  .text :global(:is(h1, h2, h3, h4, h5, h6)) { font-size: 18px; font-weight: var(--eden-weight-title); line-height: 1.3; margin: 1.1em 0 0.4em; }
  .text :global(:first-child) { margin-top: 0; }
  .text :global(:is(ul, ol)) { padding-inline-start: 1.4em; }
  .text :global(li + li) { margin-top: 0.3em; }
  .text :global(a) { color: inherit; font-weight: var(--eden-weight-label); text-decoration-color: var(--eden-muted); text-decoration-thickness: 2px; text-underline-offset: 4px; }
  /* The number of a source, after what comes from it. */
  .text :global(sup) { font-size: 13px; line-height: 1; vertical-align: 0.35em; margin-inline-start: 3px; }
  .text :global(sup a) { display: inline-block; min-width: 20px; padding: 4px 5px; border-radius: var(--eden-radius-pill); background: var(--eden-highlight); text-align: center; text-decoration: none; }
  .text :global(sup a:hover) { background: var(--eden-accent); color: var(--eden-on-accent); }
  .text :global(code) { font: 0.94em/1.55 "Cascadia Code", Consolas, monospace; background: var(--eden-bg); border-radius: 7px; padding: 0.1em 0.4em; }
  .text :global(pre) { background: var(--eden-bg); border-radius: var(--eden-radius-s); padding: 14px 18px; overflow-x: auto; }
  .text :global(pre code) { background: none; padding: 0; }
  .text :global(blockquote) { border-inline-start: 4px solid var(--eden-accent); padding-inline-start: 16px; }
  .text :global(table) { border-collapse: collapse; display: block; overflow-x: auto; }
  .text :global(:is(th, td)) { border-bottom: 2px solid var(--eden-bg); padding: 7px 18px 7px 0; text-align: start; }
  .text :global(hr) { border: 0; border-top: 2px solid var(--eden-bg); margin: 1.2em 0; }
  .text.found, .mine.found { outline: 3px solid var(--eden-accent); }
  .foot .back, .foot .back:hover { background: var(--eden-accent); color: var(--eden-on-accent); padding: 6px 18px; }
  .hint { color: var(--eden-muted); margin: 6px 0 0 8px; }
  .error { margin: 10px 0 0 8px; }
  .foot { flex-wrap: wrap; display: flex; align-items: center; gap: 4px; margin: 4px 0 0 8px; }
  .foot button { color: var(--eden-muted); font-weight: var(--eden-weight-label); border-radius: var(--eden-radius-pill); padding: 6px 12px; }
  .foot button:hover { background: var(--eden-surface); }
</style>
