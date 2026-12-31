<script lang="ts">
  // Services that Eden can use, and Claude, which can use Eden.
  import { tick } from "svelte";
  import Connector from "./Connector.svelte";
  import { choose, eden, invoke, type Connector as Info } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { CHECK, PLUS } from "./icons";
  import Logo from "./Logo.svelte";

  type Overview = { all: Info[]; google: boolean; node: boolean };

  let all = $state<Overview | null>(null);
  let open = $state<string | null>(null);
  let dialog = $state<Connector>();
  let command = $state("");
  let copied = $state(false);
  let note = $state("");

  const load = async () => {
    all = await invoke<Overview>("connectors");
  };
  load();
  invoke<string>("claude_command").then((text) => (command = text));

  const connected = $derived(all?.all.filter((c) => c.connected) ?? []);
  const known = $derived(all?.all.filter((c) => c.way !== "own") ?? []);
  const groups = $derived([...new Set(known.map((c) => c.group))]);
  const shown = $derived(open === "new" ? null : all?.all.find((c) => c.id === open));

  async function show(id: string) {
    open = id;
    await tick();
    dialog?.open();
  }

  async function turn(connector: Info, on: boolean) {
    await invoke("switch_service", { id: connector.id, on });
    load();
  }

  async function run(action: () => Promise<unknown>) {
    note = "";
    try {
      await action();
    } catch (why) {
      note = `That did not work: ${why}.`;
    }
  }

  async function copy() {
    await navigator.clipboard.writeText(command);
    copied = true;
    setTimeout(() => (copied = false), 2000);
  }

  const can = (c: Info) => {
    const reads = c.tools.filter(([, reads]) => reads).length;
    if (c.way === "own" || !reads) return `${c.tools.length === 1 ? "1 tool" : `${c.tools.length} tools`}, and Eden always asks you first`;
    return `${c.tools.length === 1 ? "1 tool" : `${c.tools.length} tools`}, ${reads === c.tools.length ? "all of them only read" : `${c.tools.length - reads} of them ${c.tools.length - reads === 1 ? "asks" : "ask"} you first`}`;
  };
</script>

<div class="page">
  <header><h1>Connectors</h1></header>
  <p>Connect Eden to services you use, and ask things like “any new mail from Ada?”. You sign in on the service’s own page, so Eden never sees your password. Eden asks you with a click before it changes, sends or deletes anything there.</p>
  {#if connected.length}
    <h2>Connected</h2>
    <ul>
      {#each connected as c (c.id)}
        <li>
          <Logo of={c.id} name={c.name} />
          <span class="what"><strong>{c.name}</strong><span class="hint">{can(c)}</span></span>
          <button class="link" onclick={() => show(c.id)} aria-label="Details of {c.name}">Details</button>
          <label class="switch"><input type="checkbox" role="switch" checked={c.on} onchange={(e) => turn(c, e.currentTarget.checked)} aria-label={c.name} /><span>{c.on ? "On" : "Off"}</span></label>
        </li>
      {/each}
    </ul>
  {/if}
  {#each groups as group (group)}
    <h2>{group}</h2>
    <div class="grid">
      {#each known.filter((c) => c.group === group) as c (c.id)}
        <button onclick={() => show(c.id)}>
          <Logo of={c.id} name={c.name} /><span>{c.name}</span>
          {#if c.connected}<span class="saved" title="Connected"><Icon path={CHECK} /></span>{/if}
        </button>
      {/each}
    </div>
  {/each}
  <h2>Another one</h2>
  <p>Eden can use any service that speaks the Model Context Protocol (MCP), at an address or as a program on this computer.</p>
  <div class="grid"><button onclick={() => show("new")}><Icon path={PLUS} /><span>Add your own</span></button></div>

  {#if eden.choices}
    <h2>Eden in Claude</h2>
    <p>The other way round: Claude can look at your calendar, reminders and notes in Eden, and add to them. It cannot remove anything, and has no access to your chats, memory or files.</p>
    <ul>
      <li>
        <Logo of="claude" name="Claude" />
        <span class="what"><strong>Let Claude use Eden</strong><span class="hint">Only the Claude apps on this computer. What Claude looks up goes to Anthropic.</span></span>
        <label class="switch"><input type="checkbox" role="switch" checked={eden.choices.claude} onchange={(e) => run(() => choose({ claude: e.currentTarget.checked }))} aria-label="Let Claude use Eden" /><span>{eden.choices.claude ? "On" : "Off"}</span></label>
      </li>
    </ul>
    {#if eden.choices.claude}
      <h3>Claude Desktop</h3>
      <p>Claude opens and asks whether to install the extension Eden.</p>
      <button class="gold" onclick={() => run(() => invoke("add_to_claude"))}>Add to Claude Desktop</button>
      <h3>Claude Code</h3>
      <p>Run this once in a terminal:</p>
      <div class="command"><code>{command}</code><button class="plain" onclick={copy}>{copied ? "Copied" : "Copy"}</button></div>
    {/if}
    {#if note}<p class="error" role="alert">{note}</p>{/if}
  {/if}
  <p class="small">What a service answers goes to your language model, so that it can tell you. Sign-ins are kept in the Windows Credential Manager. You can also end Eden’s access on the service’s own page.</p>
</div>
{#if open && all}{#key open}<Connector bind:this={dialog} connector={shown ?? null} google={all.google} node={all.node} changed={load} />{/key}{/if}

<style>
  ul { margin: 10px 0 0; }
  h3 { font-size: 18px; margin: 20px 0 4px; }
  .page li { align-items: center; gap: 16px; }
  .hint { display: block; color: var(--eden-muted); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(196px, 1fr)); gap: 8px; margin-top: 14px; }
  .grid button { display: flex; align-items: center; gap: 14px; min-height: 60px; padding: 8px 18px; border-radius: 20px; background: var(--eden-surface); text-align: left; font-weight: var(--eden-weight-label); line-height: 1.3; transition: background var(--eden-fast); }
  .grid button:hover { background: var(--picked); color: var(--on-picked); }
  .grid button > :global(svg:not(.logo)) { width: 24px; height: 24px; }
  .saved { display: grid; margin-left: auto; }
  .saved :global(svg) { width: 22px; height: 22px; stroke-width: 3; }
  .gold { margin-top: 12px; }
  .command { display: flex; align-items: center; gap: 10px; margin-top: 10px; }
  code { flex: 1; min-width: 0; font-size: 14px; padding: 12px 16px; border-radius: var(--eden-radius-s); background: var(--eden-surface); overflow-wrap: anywhere; user-select: all; }
  .error { margin-top: 14px; }
  .small { border-top: 2px solid var(--line); padding: 24px 0 0; margin-top: 32px; }
</style>
