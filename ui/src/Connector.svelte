<script lang="ts">
  // One service: how to connect it, and what it can do then.
  import { onDestroy } from "svelte";
  import { invoke, type Connector } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { CROSS } from "./icons";
  import Logo from "./Logo.svelte";

  /** Without a connector, the user adds one of their own. */
  let { connector, google, node, changed }: { connector: Connector | null; google: boolean; node: boolean; changed: () => Promise<void> } = $props();
  let dialog: HTMLDialogElement;
  let [token, id, secret, name, place] = $state(["", "", "", "", ""]);
  let busy = $state(false);
  let telling = $state("");
  let error = $state("");
  let done = $state("");
  let other = $state(false);
  let timer = 0;

  const asksGoogle = $derived(connector?.way === "google" && (!google || other));
  const title = $derived(connector?.name ?? "Add your own");

  export function open() {
    [error, done, other] = ["", "", false];
    dialog.showModal();
  }

  async function run(action: () => Promise<unknown>, after: string) {
    [busy, error, done, telling] = [true, "", "", ""];
    // Eden says what the user has to do meanwhile.
    timer = window.setInterval(async () => (telling = await invoke<string>("connecting")), 700);
    try {
      await action();
      done = after;
    } catch (why) {
      error = `Not connected: ${why}.`;
    }
    clearInterval(timer);
    busy = false;
    await changed();
  }

  async function connect() {
    if (asksGoogle) {
      try {
        await invoke("save_google", { id, secret });
      } catch (why) {
        error = `Not saved: ${why}.`;
        return;
      }
      [id, secret, other] = ["", "", false];
      await changed();
    }
    await run(() => invoke("connect_service", { id: connector!.id, token }), `${title} is connected.`);
    if (!error) token = "";
  }

  const add = () =>
    run(async () => {
      await invoke("add_service", { name, place });
      [name, place] = ["", ""];
    }, "Connected. It is in the list now.");

  async function disconnect() {
    error = "";
    try {
      await invoke("disconnect_service", { id: connector!.id });
      if (connector!.way === "own") dialog.close();
      done = "Disconnected.";
    } catch (why) {
      error = `Not disconnected: ${why}.`;
    }
    await changed();
  }

  const stop = () => busy && invoke("stop_connecting");
  const page = (id: string) => invoke("open_service_page", { id });
  onDestroy(() => clearInterval(timer));
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} aria-label={title} onclose={stop} onclick={(e) => e.target === dialog && !busy && dialog.close()}>
  <div class="inside">
    <header>{#if connector}<Logo of={connector.id} name={connector.name} />{/if}<h2>{title}</h2><button class="icon" aria-label="Close" onclick={() => dialog.close()}><Icon path={CROSS} /></button></header>
    {#if connector}
      <p class="about">{connector.about}{connector.way === "own" ? "" : "."}</p>
      {#if !connector.connected}
        <form onsubmit={(e) => { e.preventDefault(); connect(); }}>
          {#if connector.way === "google"}
            {#if asksGoogle}
              <p>Google only lets apps in that it knows, and Eden is not registered there. So you make your own free entry for Eden once, and it works for all Google services here:</p>
              <ol>
                <li><button type="button" class="link" onclick={() => page("google")}>Open Google Cloud</button> and sign in. The page helps you to make a client for a desktop app, called Eden.</li>
                <li>Copy the client ID and the client secret that it shows into these boxes.</li>
              </ol>
              <label>Client ID<input type="text" bind:value={id} required autocomplete="off" spellcheck="false" placeholder="….apps.googleusercontent.com" /></label>
              <label>Client secret<input type="password" bind:value={secret} required autocomplete="off" spellcheck="false" /></label>
              <p class="hint">Google may say that it has not checked this app. That is your own entry. If you have to sign in again every week, set it to “In production” under Audience.</p>
            {:else}
              <p>Sign in with Google in your browser. It shows what Eden may do. <button type="button" class="link" onclick={() => (other = true)}>Use another client</button></p>
            {/if}
          {:else if connector.way === "program"}
            <p><strong>This is not from Microsoft.</strong> Microsoft has no official connector for private accounts, so Eden uses <button type="button" class="link" onclick={() => page(connector.id)}>ms-365-mcp-server</button>, an open program by Softeria. Connecting downloads version 0.209.1 from npm and runs it on this computer. It gets access to your mail, calendar, contacts, tasks and files.</p>
            {#if !node}<p class="error">It needs Node.js 20 or newer, which is not on this computer. <button type="button" class="link" onclick={() => page("node")}>Get Node.js</button></p>{/if}
          {:else if connector.way === "token"}
            <p>{connector.name} wants a token. <button type="button" class="link" onclick={() => page(connector.id)}>Make one</button>, choose only what Eden should be able to do, and paste it here.</p>
            <label>Token<input type="password" bind:value={token} required autocomplete="off" spellcheck="false" /></label>
          {:else if connector.way === "sign_in"}
            <p>Your browser opens. Sign in there, and allow Eden what it may do.</p>
          {:else}
            <p>You do not need an account for this one.</p>
          {/if}
          <div class="row">
            <button class="gold" disabled={busy || (connector.way === "program" && !node)}>{busy ? "Connecting…" : connector.way === "program" ? "Download and connect" : asksGoogle ? "Save and sign in" : "Connect"}</button>
            {#if busy}<button type="button" class="plain" onclick={stop}>Stop</button>{/if}
          </div>
        </form>
      {/if}
    {:else}
      <form onsubmit={(e) => { e.preventDefault(); add(); }}>
        <label>Name<input type="text" bind:value={name} required maxlength="40" autocomplete="off" /></label>
        <label>Address or command<input type="text" bind:value={place} required autocomplete="off" spellcheck="false" placeholder="https://… or npx -y some-mcp-server" /></label>
        <p class="hint">Only add what you trust. A command runs on this computer with your rights. Eden asks you each time before it uses a service that you have added.</p>
        <div class="row">
          <button class="gold" disabled={busy || !name.trim() || !place.trim()}>{busy ? "Connecting…" : "Connect"}</button>
          {#if busy}<button type="button" class="plain" onclick={stop}>Stop</button>{/if}
        </div>
      </form>
    {/if}
    {#if busy && telling}<p class="telling" role="status">{telling}</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{:else if done}<p class="told" role="status">{done}</p>{/if}
    {#if connector?.connected}
      <h3>What it can do</h3>
      <ul>
        {#each connector.tools as [tool, reads], i (i)}<li><span>{tool}</span><span class="hint">{connector.way === "own" || !reads ? "Asks you" : "Only reads"}</span></li>{/each}
      </ul>
      <button class="plain" onclick={disconnect}>Disconnect</button>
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
  .about { overflow-wrap: anywhere; }
  form { display: grid; gap: 14px; margin-top: 14px; }
  label { display: grid; gap: 4px; font-weight: var(--eden-weight-label); }
  label input { font-weight: var(--eden-weight-body); width: 100%; }
  ol { margin: 0; padding-left: 24px; display: grid; gap: 8px; }
  .row { display: flex; gap: 10px; }
  ul { list-style: none; padding: 6px 16px; margin: 0 0 16px; max-height: 260px; overflow-y: auto; border-radius: var(--eden-radius-s); background: var(--eden-surface); }
  li { overflow-wrap: anywhere; }
  ul li { display: flex; justify-content: space-between; gap: 16px; padding: 5px 0; }
  .hint { color: var(--eden-muted); }
  ul .hint { flex: none; }
  .telling, .error, .told { margin-top: 14px; }
  .telling { font-weight: var(--eden-weight-label); user-select: text; overflow-wrap: anywhere; }
</style>
