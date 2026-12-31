<script lang="ts">
  // One service: its key, and the model it answers with.
  import { invoke, type Service } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { CROSS } from "./icons";
  import KeyForm from "./KeyForm.svelte";
  import Logo from "./Logo.svelte";

  let { service, changed }: { service: Service; changed: () => Promise<void> } = $props();
  let dialog: HTMLDialogElement;
  let models = $state<string[] | null>(null);
  let words = $state("");
  let error = $state("");

  const found = $derived((models ?? []).filter((m) => words.toLowerCase().split(/\s+/).every((word) => m.toLowerCase().includes(word))));

  async function load() {
    [models, error] = [null, ""];
    if (!service.saved || service.search) return;
    try {
      models = await invoke<string[]>("service_models", { id: service.id });
    } catch (why) {
      error = `The models are not listed: ${why}.`;
    }
  }

  export function open() {
    words = "";
    load();
    dialog.showModal();
  }

  async function use(model: string) {
    error = "";
    try {
      await invoke("set_service_model", { id: service.id, model });
    } catch (why) {
      error = `Not changed: ${why}.`;
    }
    await changed();
  }

  async function keyChanged() {
    await changed();
    load();
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} aria-label={service.name} onclick={(e) => e.target === dialog && dialog.close()}>
  <div class="inside">
    <header><Logo of={service.id} name={service.name} /><h2>{service.name}</h2><button class="icon" aria-label="Close" onclick={() => dialog.close()}><Icon path={CROSS} /></button></header>
    <KeyForm id={service.id} name="API key" about={service.about} free={service.free} saved={service.saved} changed={keyChanged} />
    {#if service.saved && !service.search}
      <h3>Model</h3>
      {#if models && models.length > 8}<input type="text" bind:value={words} placeholder="Search {models.length} models" aria-label="Search models" autocomplete="off" spellcheck="false" />{/if}
      {#if models}
        <div class="models" role="radiogroup" aria-label="Model">
          {#each found.slice(0, 100) as model (model)}
            <label class={{ chosen: model === service.model }}><input type="radio" name="model-{service.id}" checked={model === service.model} onchange={() => use(model)} /><span>{model}</span></label>
          {:else}
            <p>No model has this in its name.</p>
          {/each}
        </div>
        {#if service.id === "groq"}<p class="hint">Groq’s second model looks at pictures, and takes over when the free requests of this one are used up.</p>{/if}
      {:else if !error}
        <p class="hint">Asking {service.name} which models there are…</p>
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
    {/if}
  </div>
</dialog>

<style>
  dialog { margin: auto; width: min(560px, 100% - 32px); max-height: calc(100% - 48px); padding: 0; border: 0; border-radius: 28px; background: var(--eden-bg); color: var(--eden-text); }
  dialog::backdrop { background: color-mix(in srgb, var(--eden-color-night) 65%, transparent); }
  .inside { padding: 20px 26px 26px; }
  header { display: flex; align-items: center; gap: 14px; margin-bottom: 8px; }
  header :global(.logo) { width: 30px; height: 30px; }
  h2 { flex: 1; margin: 0; font-size: 26px; }
  header button { margin-right: -10px; }
  h3 { font-size: 18px; margin: 22px 0 8px; }
  .inside > input { width: 100%; margin-bottom: 8px; }
  .models { max-height: 260px; overflow-y: auto; border-radius: var(--eden-radius-s); background: var(--eden-surface); padding: 6px; }
  label { position: relative; display: flex; align-items: center; min-height: 38px; padding: 4px 14px; border-radius: 12px; cursor: pointer; overflow-wrap: anywhere; line-height: 1.3; }
  label:hover { outline: 2px solid var(--picked); outline-offset: -2px; }
  label:has(:focus-visible) { outline: 3px solid var(--eden-focus); outline-offset: -3px; }
  label.chosen { background: var(--picked); color: var(--on-picked); font-weight: var(--eden-weight-label); }
  label span { min-width: 0; }
  label input { position: absolute; inset: 0; opacity: 0; min-height: 0; cursor: pointer; }
  .models p { padding: 8px 14px; }
  .hint { color: var(--eden-muted); margin-top: 8px; }
  .error { margin-top: 12px; }
</style>
