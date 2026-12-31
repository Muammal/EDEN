<script lang="ts">
  // The model that answers in the chat.
  import { eden, invoke, loadKeys } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { CHECK, DOWN } from "./icons";
  import Logo from "./Logo.svelte";
  import Menu from "./Menu.svelte";
  import { modelTitle, shortModel } from "./models";

  type Choice = { id: string; service: string; name: string; model: string; free: boolean };
  type Models = { chosen: string; services: Choice[]; local: string[] | null; ollama: boolean };

  let { problem = $bindable() }: { problem: string } = $props();
  let now = $state<Models | null>(null);
  let menu: Menu;
  let starting = $state(false);

  async function load() {
    now = await invoke<Models>("chat_models");
  }
  // Again whenever a key or a model is added or removed.
  $effect(() => {
    void eden.models;
    load();
  });

  const LOCAL = "local:";
  const here = $derived(now?.chosen.startsWith(LOCAL) ? now.chosen.slice(LOCAL.length) : "");
  const chosen = $derived(now?.services.find((choice) => choice.id === now?.chosen));
  const name = $derived(here ? modelTitle(here).title : chosen ? shortModel(chosen.model) : "Automatic");

  async function show(event: MouseEvent) {
    const by = event.currentTarget as HTMLElement;
    const { left, top } = by.getBoundingClientRect();
    menu.open(left, top - 6, by, true);
    await load();
    menu.again();
  }

  async function use(id: string) {
    menu.close();
    problem = "";
    try {
      await invoke("use_chat_model", { id });
    } catch (why) {
      problem = `The model was not changed: ${why}.`;
    }
    loadKeys();
  }

  async function start() {
    starting = true;
    try {
      await invoke("start_ollama");
      for (let i = 0; i < 12 && !now?.local; i++) {
        await new Promise((done) => setTimeout(done, 1000));
        await load();
      }
      menu.again();
    } catch (why) {
      problem = `Ollama did not start: ${why}.`;
    }
    starting = false;
  }

  function go(page: "keys" | "local") {
    menu.close();
    eden.view = page;
  }
</script>

<button type="button" class={["model", { picked: !!now?.chosen }]} aria-haspopup="menu" aria-label="Model that answers: {name}" title="Choose the model that answers" onclick={show}>
  {#if chosen}<Logo of={chosen.service} name={chosen.name} />{:else if here}<Logo of="ollama" name={here} />{/if}<span class="name">{name}</span><Icon path={DOWN} />
</button>

<Menu bind:this={menu} label="The model that answers" wide>
  {#if now}
    {#snippet tick(on: boolean)}{#if on}<Icon path={CHECK} />{/if}{/snippet}
    <button role="menuitemradio" aria-checked={!now.chosen} onclick={() => use("")}><span><strong>Automatic</strong><small>The free ones, one after another</small></span>{@render tick(!now.chosen)}</button>
    {#if now.services.length}
      <h3>API services</h3>
      {#each now.services as choice (choice.id)}
        <button role="menuitemradio" aria-checked={now.chosen === choice.id} onclick={() => use(choice.id)}><Logo of={choice.service} name={choice.name} /><span>{choice.name}{choice.free ? "" : ", paid"}<small>{shortModel(choice.model)}</small></span>{@render tick(now.chosen === choice.id)}</button>
      {/each}
    {/if}
    {#if now.local?.length || now.ollama}
      <h3>On this computer</h3>
      {#each now.local ?? [] as model (model)}
        <button role="menuitemradio" aria-checked={here === model} onclick={() => use(LOCAL + model)}><Logo of="ollama" name={model} /><span>{modelTitle(model).title}</span>{@render tick(here === model)}</button>
      {/each}
      {#if !now.local}<button role="menuitem" disabled={starting} onclick={start}><Logo of="ollama" /><span>{starting ? "Starting Ollama…" : "Start Ollama to see them"}</span></button>{/if}
      <p>Nothing you say goes to another model while one of these is chosen. Web searches still go out.</p>
    {/if}
    <div class="more"><button role="menuitem" onclick={() => go("keys")}>Add a service</button><button role="menuitem" onclick={() => go("local")}>Local models</button></div>
  {/if}
</Menu>

<style>
  .model { display: flex; align-items: center; gap: 8px; flex: none; height: 48px; max-width: 210px; padding: 0 10px 0 14px; border-radius: var(--eden-radius-pill); color: var(--eden-color-sun); transition: background var(--eden-fast); }
  .model:hover { background: light-dark(var(--eden-color-charcoal), var(--eden-color-night)); }
  .model:focus-visible { outline-color: var(--eden-color-light); outline-offset: 0; }
  .model :global(svg) { width: 19px; height: 19px; flex: none; }
  @media (max-width: 560px) { .model { max-width: 132px; padding: 0 4px 0 8px; } }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  h3 { padding: 10px 12px 4px; font-size: 14px; font-weight: var(--eden-weight-label); color: var(--eden-color-sun); }
  small { display: block; overflow: hidden; text-overflow: ellipsis; font-size: 14px; line-height: 1.3; color: var(--eden-color-sand); }
  button:has(small) { padding-block: 6px; line-height: 1.3; }
  p { font-size: 14px; }
  .more { display: flex; margin-top: 4px; padding-top: 4px; border-top: 2px solid var(--eden-color-night); }
  .more button { justify-content: center; text-decoration: underline; text-underline-offset: 4px; }
</style>
