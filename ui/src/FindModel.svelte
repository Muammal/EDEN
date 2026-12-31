<script lang="ts">
  // Finds models on Hugging Face that suit this computer, and installs them.
  import { onMount } from "svelte";
  import { invoke } from "./eden.svelte";
  import { modelName } from "./models";
  import Icon from "./Icon.svelte";
  import { SEARCH } from "./icons";

  type Fit = "good" | "slow" | "disk" | "too_big";
  type Candidate = {
    name: string; title: string; publisher: string; known: boolean; page: string; billions: number; bytes: number; needs: number;
    fit: Fit; on_graphics: boolean; sees: boolean; tools: boolean; thinks: boolean; licence: string | null; downloads: number; newer: boolean;
  };
  type Machine = { processor: string; memory: number; memory_free: number; graphics: { name: string; memory: number } | null; disk_free: number };
  type Search = { machine: Machine; ollama: { version: string; newest: string | null } | null; models: Candidate[] };
  type Job = { name: string; title: string; stage: "starting" | "downloading" | "testing" | "ready" | "cancelled" | "failed"; done: number; total: number; speed: number | null; problem: string };

  let { installed, changed }: { installed: string[]; changed: () => void } = $props();

  let words = $state("");
  /** What was searched for, or empty for suggestions. */
  let asked = $state("");
  let found = $state<Search | null>(null);
  let searching = $state(false);
  let error = $state("");
  let job = $state<Job | null>(null);
  const there = (name: string) => installed.some((other) => modelName(other) === modelName(name));
  const working = $derived(!!job && ["starting", "downloading", "testing"].includes(job.stage));

  async function search(what: string) {
    [searching, error] = [true, ""];
    try {
      found = await invoke<Search>("find_models", { words: what });
      asked = what;
    } catch (why) {
      error = `Hugging Face: ${why}.`;
    }
    searching = false;
  }

  let last = { at: 0, done: 0 };
  /** Bytes in a second, evened out. */
  let pace = $state(0);
  async function look() {
    const was = working;
    job = await invoke<Job | null>("installing");
    if (job?.stage === "downloading") {
      const now = performance.now();
      if (last.at && job.done > last.done) {
        const fresh = ((job.done - last.done) / (now - last.at)) * 1000;
        pace = pace ? pace * 0.8 + fresh * 0.2 : fresh;
      }
      last = { at: now, done: job.done };
    }
    if (was && !working) changed();
  }
  onMount(() => {
    look();
    const timer = setInterval(() => working && look(), 700);
    return () => clearInterval(timer);
  });

  async function install(model: Candidate) {
    error = "";
    [last, pace] = [{ at: 0, done: 0 }, 0];
    try {
      await invoke("install_model", { name: model.name, title: model.title, bytes: model.bytes });
      await look();
    } catch (why) {
      error = `Not installed: ${why}.`;
    }
  }

  const gb = (bytes: number) => `${(bytes / 1e9).toFixed(1)} GB`;
  /** Memory is counted in larger steps than files. */
  const gib = (bytes: number) => `${Math.round(bytes / 2 ** 30)} GB`;
  const left = $derived.by(() => {
    if (!job || !pace) return "";
    const minutes = (job.total - job.done) / pace / 60;
    return minutes < 1 ? ", less than a minute left" : minutes < 90 ? `, about ${Math.round(minutes)} min left` : `, about ${Math.round(minutes / 60)} hours left`;
  });

  const verdict: Record<Fit, string> = { good: "Suits this computer", slow: "Runs, but slowly", disk: "Not enough disk space", too_big: "Too large for this computer" };
  function because(model: Candidate, machine: Machine) {
    const needs = `needs about ${gb(model.needs)} of memory while it answers`;
    if (model.fit === "too_big") return `It ${needs}.`;
    if (model.fit === "disk") return `The download takes ${gb(model.bytes)} and 3 GB should stay free, but only ${gb(machine.disk_free)} are free.`;
    const where = model.on_graphics ? "runs on the graphics card alone" : machine.graphics ? "shares the work between graphics card and processor" : "runs on the processor";
    return `It ${needs}, and ${where}.`;
  }
  const can = (model: Candidate) =>
    [model.tools ? "Sets reminders and opens things" : "Can only talk", model.sees && "looks at pictures", model.thinks && "may think before it answers"].filter(Boolean).join(", ");
</script>

<h3>Find a model</h3>
<p>Eden searches Hugging Face, where models are free to download, and compares each one with this computer.</p>

{#if job && job.stage !== "cancelled" && (job.stage !== "ready" || there(job.name))}
  <div class="job" role="status">
    {#if job.stage === "starting"}
      <strong>Starting Ollama</strong>
    {:else if job.stage === "downloading"}
      <strong>Downloading {job.title}</strong>
      <progress max={job.total} value={job.done} aria-label="Downloaded"></progress>
      <span>{gb(job.done)} of {gb(job.total)}{left}</span>
    {:else if job.stage === "testing"}
      <strong>Trying out {job.title}</strong>
      <span>It loads and writes its first sentences. That can take a minute.</span>
    {:else if job.stage === "ready"}
      <strong>{job.title} is ready</strong>
      <span>{job.speed ? `It wrote about ${Math.round(job.speed)} words a second here. ` : ""}From now on it answers when no other model does. You can also choose it in the chat.</span>
    {:else}
      <strong>{job.title} is not ready</strong>
      <span>{job.problem.charAt(0).toUpperCase() + job.problem.slice(1)}.</span>
    {/if}
    {#if working && job.stage !== "testing"}<button class="link" onclick={() => invoke("cancel_install")}>Cancel</button>{/if}
  </div>
{:else if job?.stage === "cancelled"}
  <p class="hint" role="status">Cancelled. If you install {job.title} again soon, the download goes on where it stopped.</p>
{/if}

<div class="row">
  <button class="gold" disabled={searching} onclick={() => { words = ""; search(""); }}>{searching && !words ? "Comparing…" : "Suggest models for this computer"}</button>
  <form onsubmit={(e) => { e.preventDefault(); if (words.trim()) search(words.trim()); }}>
    <input type="text" bind:value={words} maxlength="60" autocomplete="off" spellcheck="false" placeholder="Or a name, like “gemma”" aria-label="Search models by name" />
    <button class="round" disabled={searching || !words.trim()} aria-label="Search" title="Search"><Icon path={SEARCH} /></button>
  </form>
</div>
{#if error}<p class="error" role="alert">{error}</p>{/if}

{#if found}
  {const machine = $derived(found.machine)}
  <p class="hint">This computer: {machine.processor.replace(/\((R|TM)\)/g, "")}, {gib(machine.memory)} of memory, {machine.graphics ? `${machine.graphics.name} with ${gib(machine.graphics.memory)}` : "no graphics card that Ollama can use"}, {gb(machine.disk_free)} free on the disk.</p>
  {#if !found.ollama}
    <p class="note">Ollama runs the models, and is not on this computer yet. <button class="link" onclick={() => invoke("start_ollama")}>Get Ollama</button></p>
  {:else if found.ollama.newest}
    <p class="note">Your Ollama is version {found.ollama.version}, and {found.ollama.newest} is there. Newer models need the newer one. <button class="link" onclick={() => invoke("open_link", { url: "https://ollama.com/download" })}>Get the new version</button></p>
  {/if}
  {#if !found.models.length}
    <p>{asked ? `Nothing that Eden can use is called “${asked}”.` : "Eden found nothing that suits this computer."}</p>
  {:else}
    <ul class={{ busy: searching }}>
      {#each found.models as model, i (model.name)}
        <li>
          <span class="what">
            <strong>{model.title}</strong>{#if !asked && i === 0 && model.fit === "good"}<span class="best">Best choice</span>{/if}
            <span class={["fit", model.fit]}>{verdict[model.fit]}</span>
            <span class="hint">{because(model, machine)}</span>
            <span class="hint">{can(model)}.</span>
            {#if model.newer}<span class="hint">It came out after your Ollama, which may not be able to run it.</span>{/if}
            <span class="hint">From <button class="link" onclick={() => invoke("open_link", { url: model.page })}>{model.publisher}</button>{model.known ? "" : ", whom Eden does not know. Anybody can publish models there"}. {model.licence && model.licence !== "other" ? `Licence: ${model.licence}` : "See its page for the licence"}.</span>
          </span>
          {#if there(model.name)}
            <span class="there">Installed</span>
          {:else if model.fit === "good" || model.fit === "slow"}
            <button class="plain" disabled={working || !found.ollama} onclick={() => install(model)} aria-label="Install {model.title}, {gb(model.bytes)}">Install<small>{gb(model.bytes)}</small></button>
          {/if}
        </li>
      {/each}
    </ul>
    <p class="hint">After the download, Eden tries the model out and switches it on. How well a model answers is an estimate from its size, its age and how many people use it.</p>
  {/if}
{/if}

<style>
  h3 { font-size: 18px; margin: 30px 0 4px; }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin: 16px 0; }
  form { display: flex; flex: 1 1 280px; gap: 6px; }
  form input { flex: 1; min-width: 0; }
  .round { display: grid; place-items: center; flex: none; width: 46px; height: 46px; border-radius: 50%; background: var(--eden-surface); }
  .round :global(svg) { width: 22px; height: 22px; }
  .round:disabled { opacity: 0.5; }
  .hint { color: var(--eden-muted); }
  .what .hint { display: block; }
  .job, .note { background: var(--eden-surface); border-radius: 20px; padding: 14px 20px; margin: 16px 0; max-width: none; }
  .job { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; }
  progress { appearance: none; width: 100%; height: 12px; border: 0; }
  progress::-webkit-progress-bar { background: light-dark(var(--eden-color-light), var(--eden-color-night)); border-radius: 6px; }
  progress::-webkit-progress-value { background: var(--eden-accent); border-radius: 6px; }
  ul { margin: 12px 0; }
  .busy { opacity: 0.5; }
  li { align-items: flex-start; }
  .fit { display: block; font-weight: var(--eden-weight-label); }
  .best { display: inline-block; margin-inline-start: 10px; padding: 1px 12px; border-radius: var(--eden-radius-pill); background: var(--eden-accent); color: var(--eden-on-accent); font-size: 14px; }
  .plain { flex: none; display: flex; flex-direction: column; align-items: center; line-height: 1.25; padding-block: 6px; }
  small { font-size: 13px; font-weight: 400; }
  .there { flex: none; color: var(--eden-muted); }
</style>
