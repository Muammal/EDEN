<script lang="ts">
  import { tick } from "svelte";
  import { eden, loadKeys, type Service as Info } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { CHECK } from "./icons";
  import Left from "./Left.svelte";
  import Logo from "./Logo.svelte";
  import Service from "./Service.svelte";

  let all = $state<Info[]>([]);
  let open = $state<string | null>(null);
  let dialog = $state<Service>();

  const load = async () => {
    all = await loadKeys();
  };
  load();

  const connected = $derived(all.filter((s) => s.saved));
  const shown = $derived(all.find((s) => s.id === open));
  const groups = $derived([
    { name: "With a free plan", about: "Eden goes from one to the next when free requests are used up.", list: all.filter((s) => !s.search && s.free) },
    { name: "Paid", about: "These only answer when you choose them in the chat, or when there is no free one.", list: all.filter((s) => !s.search && !s.free) },
    { name: "Web search", about: "Eden also searches without any of these, but a key makes it more reliable.", list: all.filter((s) => s.search) },
  ]);

  async function show(id: string) {
    open = id;
    await tick();
    dialog?.open();
  }
</script>

<div class="page">
  <header><h1>API services</h1></header>
  <p>A key connects Eden to a service through your own account there. One is enough, and Groq is the best to start with.</p>
  {#if connected.length}
    <h2>Connected</h2>
    <ul>
      {#each connected as service (service.id)}
        <li>
          <Logo of={service.id} name={service.name} />
          <span class="what"><strong>{service.name}</strong><span class="hint">{service.search ? "Searches the web" : service.model || "No model chosen yet"}</span></span>
          <button class="plain" onclick={() => show(service.id)} aria-label="Change {service.name}">Change</button>
        </li>
      {/each}
    </ul>
  {/if}
  {#each groups as group (group.name)}
    <h2>{group.name}</h2>
    <p>{group.about}</p>
    <div class="grid">
      {#each group.list as service (service.id)}
        <button onclick={() => show(service.id)}>
          <Logo of={service.id} name={service.name} /><span>{service.name}</span>
          {#if service.saved}<span class="saved" title="Connected"><Icon path={CHECK} /></span>{/if}
        </button>
      {/each}
    </div>
  {/each}
  <Left />
  <p class="small">Keys are kept in the Windows Credential Manager. Your voice never leaves this computer. The words you say or type go to the service that answers, and search words go to the search service.</p>
  <button class="gold back" onclick={() => (eden.view = "chat")}>Back to chat</button>
</div>
{#if shown}<Service bind:this={dialog} service={shown} changed={load} />{/if}

<style>
  ul { margin: 10px 0 0; }
  .page li { align-items: center; gap: 16px; }
  .hint { display: block; color: var(--eden-muted); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(196px, 1fr)); gap: 8px; margin-top: 14px; }
  .grid button { display: flex; align-items: center; gap: 14px; min-height: 60px; padding: 0 18px; border-radius: 20px; background: var(--eden-surface); text-align: left; font-weight: var(--eden-weight-label); transition: background var(--eden-fast); }
  .grid button:hover { background: var(--picked); color: var(--on-picked); }
  .saved { display: grid; margin-left: auto; }
  .saved :global(svg) { width: 22px; height: 22px; stroke-width: 3; }
  .small { border-top: 2px solid var(--line); padding: 24px 0 0; margin-top: 32px; }
  .back { margin-top: 24px; }
</style>
