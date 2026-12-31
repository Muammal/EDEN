<script lang="ts">
  // A model on this computer that steps in when no other one answers.
  import { invoke, loadKeys } from "./eden.svelte";
  import FindModel from "./FindModel.svelte";
  import { modelTitle } from "./models";

  type Model = { name: string; size: number; sees: boolean; tools: boolean };
  type State = { models: Model[] | null; installed: boolean; chosen: string };

  let now = $state<State | null>(null);
  let busy = $state(false);
  let error = $state("");
  /** The model whose deletion waits for a second click. */
  let sure = $state("");

  async function load() {
    now = await invoke<State>("offline_models");
  }
  load();

  async function use(name: string) {
    [busy, error] = [true, ""];
    try {
      await invoke("use_offline", { name });
    } catch (why) {
      error = `Not changed: ${why}.`;
    }
    await load();
    loadKeys();
    busy = false;
  }

  async function remove(name: string) {
    if (sure !== name) {
      sure = name;
      return;
    }
    [busy, error, sure] = [true, "", ""];
    try {
      await invoke("remove_model", { name });
    } catch (why) {
      error = `Not deleted: ${why}.`;
    }
    await load();
    loadKeys();
    busy = false;
  }

  async function start() {
    [busy, error] = [true, ""];
    try {
      await invoke("start_ollama");
      if (now?.installed) {
        for (let i = 0; i < 12 && !now?.models; i++) {
          await new Promise((done) => setTimeout(done, 1000));
          await load();
        }
        if (!now?.models) error = "Ollama has not answered yet. Try again in a moment.";
      }
    } catch (why) {
      error = `Ollama did not start: ${why}.`;
    }
    busy = false;
  }

  const size = (bytes: number) => `${(bytes / 1e9).toFixed(1)} GB`;
  const about = (model: Model) => {
    const can = [model.tools && "can set reminders and open things", model.sees && "can look at pictures"].filter(Boolean);
    return `Needs about ${size(model.size * 1.1 + 0.7e9)} of memory while it answers${can.length ? `, ${can.join(", ")}` : ", can only talk"}`;
  };
</script>

<p>These run on this computer with the free program Ollama. They need no key and no internet, but are slower and know less. You can choose one in the chat, below the message box.</p>
{#if now}
  <div class="row">
    <label class="switch">
      <input type="checkbox" role="switch" checked={!!now.chosen} disabled={busy || (!now.chosen && !now.models?.length)} onchange={(e) => use(e.currentTarget.checked ? (now?.models?.[0].name ?? "") : "")} aria-label="A model on this computer steps in when no other one answers" />
      <span>{now.chosen ? "On" : "Off"}</span>
    </label>
    <span class="steps">Step in when there is no connection or no free request left</span>
    {#if !now.models}
      <button class="plain" disabled={busy} onclick={start}>{busy ? "Starting…" : now.installed ? "Start Ollama" : "Get Ollama"}</button>
      <button class="link" disabled={busy} onclick={load}>Look again</button>
    {/if}
  </div>
  {#if !now.models}
    <p class="hint">{now.installed ? "Ollama is on this computer, but it is not running." : "Ollama is free. Install it, then come back here."}{now.chosen ? ` “${modelTitle(now.chosen).title}” steps in once it runs.` : ""}</p>
  {:else if !now.models.length}
    <p class="hint">Ollama has no model yet. Eden can find one for you.</p>
  {:else}
    <ul>
      {#each now.models as model (model.name)}
        <li>
          <label><input type="radio" name="model" checked={model.name === now.chosen} disabled={busy} onchange={() => use(model.name)} /><span class="what"><strong>{modelTitle(model.name).title}</strong><span class="hint">{about(model)}</span></span></label>
          <button class="link" disabled={busy} onclick={() => remove(model.name)} onblur={() => (sure = "")} aria-label={sure === model.name ? undefined : `Delete ${modelTitle(model.name).title}`}>{sure === model.name ? `Delete ${size(model.size)}?` : "Delete"}</button>
        </li>
      {/each}
    </ul>
    {#if !now.models.some((model) => model.tools)}<p class="hint">None of these can set reminders or open things. Eden can find one that can.</p>{/if}
  {/if}
{/if}
{#if error}<p class="error" role="alert">{error}</p>{/if}
<FindModel installed={(now?.models ?? []).map((model) => model.name)} changed={() => { load(); loadKeys(); }} />

<style>
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 20px; margin: 14px 0; }
  .hint { color: var(--eden-muted); }
  .steps { flex: 1 1 260px; }
  .what .hint { display: block; }
  ul { margin: 10px 0 14px; }
  li label { display: flex; align-items: center; gap: 14px; cursor: pointer; flex: 1; }
  li input { flex: none; width: 20px; height: 20px; min-height: 0; padding: 0; }
</style>
