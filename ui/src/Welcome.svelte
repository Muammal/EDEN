<script lang="ts">
  import { onMount } from "svelte";
  import { eden, invoke, loadKeys } from "./eden.svelte";
  import KeyForm from "./KeyForm.svelte";

  type Hearing = { level: number; microphone: string; muted: boolean };

  let hasKey = $state(false);
  let hearing = $state<Hearing>({ level: 0, microphone: "", muted: false });
  let heard = $state(false);
  let woken = $state(false);

  async function refresh() {
    hasKey = (await loadKeys()).some((k) => k.id === "groq" && k.saved);
  }
  onMount(() => {
    refresh();
    const timer = setInterval(async () => {
      hearing = await invoke<Hearing>("hearing");
      if (hearing.level > 0.45) heard = true;
    }, 100);
    return () => clearInterval(timer);
  });
  $effect(() => {
    if (eden.look === "listening") woken = true;
  });

  function finish() {
    localStorage.setItem("welcomed", "yes");
    eden.view = "chat";
  }
</script>

<div class="page">
  <h1>Welcome to Eden</h1>
  <p>Three short steps, and you can talk to your computer.</p>
  <ol>
    <li class={{ done: hasKey }}>
      <h2>Give Eden a language model</h2>
      <p>Eden thinks with a model on the internet. A free Groq account is enough and needs no payment details: sign up, create a key, and paste it here.</p>
      <div class="card">
        <KeyForm id="groq" name="Groq key" about="It is kept in the Windows Credential Manager. What you say or type goes to Groq as text." saved={hasKey} changed={refresh} />
      </div>
    </li>
    <li class={{ done: heard }}>
      <h2>Check your microphone</h2>
      {#if hearing.muted}
        <p>Eden is muted. Press Ctrl+Win+Shift+H to unmute it.</p>
      {:else if hearing.microphone}
        <p>Say something. The bar should move while you speak.</p>
        <div class="meter" aria-hidden="true"><span style:width="{hearing.level * 100}%"></span></div>
        <p class="small">{heard ? "Eden can hear you" : "Listening"} through {hearing.microphone}. Your voice stays on this computer.</p>
      {:else}
        <p>Eden has not found a microphone yet. Plug one in, and check that Windows lets desktop apps use it: Settings, Privacy &amp; security, Microphone.</p>
      {/if}
    </li>
    <li class={{ done: woken }}>
      <h2>Say “Hey Eden”</h2>
      <p>{#if woken}That worked. Ask your question right after the sound.{:else}A gold orb appears above the taskbar when Eden has heard you. You can also hold Ctrl+Win+H and speak.{/if}</p>
    </li>
  </ol>
  <button class={hasKey ? "gold" : "link"} onclick={finish}>{hasKey ? "Start using Eden" : "Skip for now"}</button>
</div>

<style>
  .page { overflow-y: auto; padding: 44px max(24px, 50% - 300px) 40px; }
  h1 { font: 400 36px/1.2 var(--serif); letter-spacing: -0.015em; margin-bottom: 8px; }
  p { color: var(--soft); max-width: 60ch; }
  ol { list-style: none; padding: 0; margin: 28px 0 24px; counter-reset: step; }
  li { counter-increment: step; position: relative; padding: 0 0 30px 48px; }
  li::before {
    content: counter(step);
    position: absolute;
    left: 0;
    top: 0;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    border: 1.5px solid var(--gold);
    color: var(--gold-text);
    font-weight: 600;
  }
  li.done::before { content: "✓" / "Done"; background: var(--gold); color: var(--on-gold); }
  li:not(:last-child)::after { content: ""; position: absolute; left: 14.5px; top: 36px; bottom: 6px; width: 1px; background: var(--line); }
  h2 { font: 500 20px/30px var(--serif); margin-bottom: 4px; }
  .card { background: var(--card); border: 1px solid var(--line); border-radius: 14px; padding: 16px 18px; margin-top: 14px; }
  .meter { height: 8px; border-radius: 99px; background: var(--hover); overflow: hidden; margin: 14px 0 8px; max-width: 420px; }
  .meter span { display: block; height: 100%; border-radius: 99px; background: var(--gold); transition: width 0.1s linear; }
  .small { font-size: 13px; }
</style>
