<script lang="ts">
  // A document that Eden has made.
  import { invoke, undo, type Act } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { DOWN } from "./icons";
  import { render } from "./markdown";

  let { act }: { act: Act } = $props();
  const id = $props.id();
  let open = $state(false);
  let problem = $state("");

  const kinds: Record<string, { name: string; icon: string }> = {
    docx: { name: "Word document", icon: "M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h4" },
    xlsx: { name: "Excel workbook", icon: "M4 5h16v14H4zM4 10h16M4 14.5h16M10 5v14" },
    pptx: { name: "PowerPoint slides", icon: "M4 5h16v11H4zM12 16v4M8.5 20h7M8 12.5l2.5-3 2 2 3-3.5" },
    pdf: { name: "PDF", icon: "M6 3h8l4 4v14H6zM14 3v4h4M9 17c3-2 4-5 3.5-7.5C12 12 13 15 16 15.5c-3-.5-5 0-7 1.5" },
  };
  const ending = $derived(act.file?.split(".").at(-1)?.toLowerCase() ?? "");
  const kind = $derived(kinds[ending] ?? kinds.docx);

  async function attempt(what: () => Promise<unknown>) {
    problem = "";
    try {
      await what();
    } catch (why) {
      problem = `${why}.`;
    }
  }
  const show = (inFolder: boolean) => attempt(() => invoke("open_document", { id: act.change, inFolder }));
</script>

<div class={["made", { undone: act.undone }]}>
  <div class="row">
    <span class="icon"><Icon path={kind.icon} /></span>
    <span class="name"><strong dir="auto" title={act.file}>{act.file}</strong><span>{act.undone ? "Undone" : kind.name}</span></span>
    {#if !act.undone && act.change !== null}
      <button class="gold" onclick={() => show(false)}>Open</button>
    {/if}
  </div>
  <div class="foot">
    {#if !act.undone && act.change !== null}
      <button onclick={() => show(true)}>Show in folder</button>
      <button onclick={() => attempt(() => undo(act))}>Undo</button>
    {/if}
    {#if act.detail}
      <button class="more" aria-expanded={open} aria-controls="{id}-text" onclick={() => (open = !open)}>What is in it<span class={["arrow", { up: open }]}><Icon path={DOWN} /></span></button>
    {/if}
  </div>
  {#if open}<div class="text" id="{id}-text" dir="auto">{@html render(act.detail)}</div>{/if}
  {#if problem}<p role="alert">{problem}</p>{/if}
</div>

<style>
  .made { max-width: 560px; margin: 6px 0 12px; padding: 14px 16px 8px; border: 2px solid var(--line); border-radius: var(--eden-radius-m); }
  .row { display: flex; align-items: center; gap: 14px; }
  .icon { display: grid; place-items: center; width: 48px; height: 48px; flex: none; border-radius: var(--eden-radius-s); background: var(--eden-highlight); }
  .icon :global(svg) { width: 26px; height: 26px; }
  .name { flex: 1; min-width: 0; display: grid; }
  .name strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name span { color: var(--eden-muted); }
  .undone .icon { background: var(--eden-surface); }
  .undone strong { text-decoration: line-through; }
  .gold { flex: none; }
  .foot { display: flex; flex-wrap: wrap; gap: 2px; margin: 6px 0 0 -8px; }
  .foot button { display: flex; align-items: center; gap: 6px; min-height: 34px; padding: 0 12px; border-radius: var(--eden-radius-pill); color: var(--eden-muted); font-weight: var(--eden-weight-label); }
  .foot button:hover { background: var(--eden-surface); }
  .arrow { display: grid; transition: transform var(--eden-fast); }
  .arrow.up { transform: rotate(180deg); }
  .arrow :global(svg) { width: 18px; height: 18px; }
  .text { max-height: 44vh; overflow-y: auto; overflow-wrap: anywhere; margin: 8px 0; padding-top: 12px; border-top: 2px solid var(--line); }
  .text :global(* + *) { margin-top: 0.6em; }
  .text :global(:is(ul, ol)) { padding-inline-start: 1.4em; }
  .text :global(:is(h1, h2, h3, h4)) { font-size: 17px; font-weight: var(--eden-weight-title); }
  .text :global(table) { border-collapse: collapse; }
  .text :global(:is(th, td)) { padding: 6px 16px 6px 0; border-bottom: 2px solid var(--line); text-align: start; }
  p { margin: 4px 0 8px; }
</style>
