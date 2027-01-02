<script lang="ts">
  // What Eden did, one line each. A line opens to show the details.
  import Diff from "./Diff.svelte";
  import { eden, undo, type Act } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { BOOKS, BULB, CALENDAR, BELL, CHECK, CLOUD, DOWN, GLOBE, LINK, LIST, MONEY, NOTE, OPEN, PAPER, PICTURE, SCREEN, SOUND, YOU } from "./icons";
  import { counted, length, rows, said } from "./log";
  import { render } from "./markdown";
  import Made from "./Made.svelte";
  import Plan from "./Plan.svelte";

  let { acts }: { acts: Act[] } = $props();
  const id = $props.id();
  const icons: Record<string, string> = { web: GLOBE, file: PAPER, picture: PICTURE, weather: CLOUD, money: MONEY, open: OPEN, screen: SCREEN, sound: SOUND, note: NOTE, time: BELL, calendar: CALENDAR, service: LINK, think: BULB, plan: LIST, you: YOU, quick: CHECK };
  const all = $derived(rows(acts));
  /** The lines that are open, by their numbers. */
  let open = $state<Record<string, boolean>>({});
  let problem = $state("");

  const notes: Partial<Record<Act["state"], string>> = { failed: "did not work", refused: "not allowed", stopped: "stopped" };

  async function takeBack(act: Act) {
    problem = "";
    try {
      await undo(act);
    } catch (why) {
      problem = `${why}.`;
    }
  }
</script>

{#snippet line(act: Act, key: string, title: string, about: string, more: boolean, ms: number)}
  <div class={["line", act.state]}>
    {#snippet words()}
      <span class="icon"><Icon path={act.title === "Research" ? BOOKS : (icons[act.kind] ?? CHECK)} /></span>
      <span class="title">{title}</span>
      {#if about}<span class="about" dir="auto" title={about}>{about}</span>{/if}
      {#if act.diff && act.detail}<span class="count">{counted(act.detail)}</span>{/if}
      {#if notes[act.state]}<span class="state">{notes[act.state]}</span>{/if}
      {#if length(ms)}<span class="time">{length(ms)}</span>{/if}
      {#if more}<span class={["arrow", { up: open[key] }]}><Icon path={DOWN} /></span>{/if}
    {/snippet}
    {#if more}
      <button class="what" aria-expanded={!!open[key]} aria-controls="{id}-{key}" onclick={() => (open[key] = !open[key])}>{@render words()}</button>
    {:else}
      <div class="what">{@render words()}</div>
    {/if}
    {#if act.change !== null && act.state === "done"}
      <button class="undo" disabled={act.undone} onclick={() => takeBack(act)}>{act.undone ? "Undone" : "Undo"}</button>
    {/if}
  </div>
{/snippet}

<section class="log" aria-label="What Eden did">
  {#each all as row, i (i)}
    {#if row.first.kind === "plan" && row.first.state === "running" && eden.ask?.question.steps.length}
      <!-- The question below shows the same steps. -->
    {:else if row.first.kind === "plan"}
      <div class="plan">
        <p><Icon path={LIST} /><strong>{row.first.state === "refused" ? "Plan, not wanted like this" : row.first.state === "running" && !row.first.done ? "Plan" : `Plan, ${row.first.done} of ${row.first.steps.length} done`}</strong></p>
        <Plan steps={row.first.steps} done={row.first.done} running={row.first.state === "running"} />
      </div>
    {:else if row.first.file && row.first.state === "done"}
      <Made act={row.first} />
    {:else if row.acts.length > 1}
      {@render line(row.first, `${i}`, row.title, "", true, row.acts.reduce((sum, a) => sum + a.ms, 0))}
      {#if open[i]}
        <div class="group" id="{id}-{i}">
          {#each row.acts as one, j (j)}
            {@render line(one, `${i}-${j}`, one.about || said(one), "", !!one.detail, one.ms)}
            {#if open[`${i}-${j}`]}{@render detail(one, `${i}-${j}`)}{/if}
          {/each}
        </div>
      {/if}
    {:else}
      {@render line(row.first, `${i}`, row.title, row.first.about, !!row.first.detail, row.first.ms)}
      {#if open[i]}{@render detail(row.first, `${i}`)}{/if}
    {/if}
  {/each}
  {#if problem}<p class="error" role="alert">{problem}</p>{/if}
</section>

{#snippet detail(act: Act, key: string)}
  <div class="detail" id="{id}-{key}" dir="auto">
    {#if act.diff}<Diff text={act.detail} />{:else}{@html render(act.detail)}{/if}
  </div>
{/snippet}

<style>
  .log { margin: 2px 0 12px; }
  .line { display: flex; align-items: center; gap: 4px; }
  .what { display: flex; align-items: center; gap: 10px; min-width: 0; min-height: 36px; padding: 0 12px 0 8px; border-radius: var(--eden-radius-pill); text-align: start; }
  button.what:hover { background: var(--eden-surface); }
  .icon { display: contents; }
  .what :global(svg) { width: 20px; height: 20px; flex: none; color: var(--eden-muted); }
  .title { font-weight: var(--eden-weight-label); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .about { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .count, .time { flex: none; color: var(--eden-muted); font-variant-numeric: tabular-nums; }
  .count { font-weight: var(--eden-weight-label); }
  .state { flex: none; font-weight: var(--eden-weight-label); }
  .state::before { content: "– " / ""; }
  .arrow { display: grid; transition: transform var(--eden-fast); }
  .arrow.up { transform: rotate(180deg); }
  .running .icon :global(svg) { animation: glow 1.4s ease-in-out infinite alternate; }
  @keyframes glow { to { opacity: 0.3; } }
  .undo { flex: none; min-height: 32px; padding: 0 14px; border-radius: var(--eden-radius-pill); font-weight: var(--eden-weight-label); color: var(--eden-muted); }
  .undo:hover:not(:disabled) { background: var(--eden-surface); }
  .group { margin-inline-start: 20px; }
  .detail, .plan { margin: 4px 0 10px; padding: 12px 18px; border: 2px solid var(--line); border-radius: var(--eden-radius-s); }
  .detail { max-height: 44vh; overflow-y: auto; overflow-wrap: anywhere; margin-inline-start: 8px; }
  .plan { border-radius: var(--eden-radius-m); padding: 14px 20px 18px; }
  .plan p { display: flex; align-items: center; gap: 10px; margin-bottom: 12px; }
  .plan p :global(svg) { width: 21px; height: 21px; color: var(--eden-muted); }
  .error { margin: 6px 0 8px 8px; }
  .detail :global(:is(p, ul, ol, pre, blockquote) + *) { margin-top: 0.6em; }
  .detail :global(:is(ul, ol)) { padding-inline-start: 1.3em; }
  .detail :global(a) { color: inherit; font-weight: var(--eden-weight-label); text-underline-offset: 4px; }
  .detail :global(blockquote) { border-inline-start: 4px solid var(--eden-accent); padding-inline-start: 14px; }
  .detail :global(pre) { white-space: pre-wrap; font: 14px/1.55 "Cascadia Code", Consolas, monospace; }
  .detail :global(code) { font: inherit; }
</style>
