<script lang="ts">
  import { onMount } from "svelte";
  import { eden, invoke, loadKeys, sunState } from "./eden.svelte";
  import KeyForm from "./KeyForm.svelte";
  import Sun from "./Sun.svelte";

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

  // Every finished step lights a part of the sun.
  const lit = $derived([0, 0.3, 0.7, 1][+hasKey + +heard + +woken]);
  const active = $derived(["listening", "thinking", "answering"].includes(sunState()));

  function finish() {
    localStorage.setItem("welcomed", "yes");
    eden.view = "chat";
  }
</script>

<div class="page">
  <Sun state={active ? sunState() : lit === 1 ? "answering" : "working"} progress={lit} level={hearing.level} />
  <h1>Hi, I’m Eden.</h1>
  <p class="lead">Three short steps, and you can talk to your computer.</p>
  <ol>
    <li class={{ done: hasKey }}>
      <h2>Give me a language model</h2>
      <p>I think with a model on the internet. A free Groq account is enough and needs no payment details: sign up, create a key, and paste it here.</p>
      <div class="card">
        <KeyForm id="groq" name="Groq key" about="It is kept in the Windows Credential Manager. What you say or type goes to Groq as text." saved={hasKey} changed={refresh} />
      </div>
    </li>
    <li class={{ done: heard }}>
      <h2>Check your microphone</h2>
      {#if hearing.muted}
        <p>I’m muted. Press Ctrl+Win+Shift+H to unmute it.</p>
      {:else if hearing.microphone}
        <p>Say something. The bar moves while I hear you.</p>
        <div class="meter" aria-hidden="true"><span style:width="{hearing.level * 100}%"></span></div>
        <p>{heard ? "I can hear you" : "Listening"} through {hearing.microphone}. Your voice stays on this computer.</p>
      {:else}
        <p>I have not found a microphone yet. Plug one in, and check that Windows lets desktop apps use it: Settings, Privacy &amp; security, Microphone.</p>
      {/if}
    </li>
    <li class={{ done: woken }}>
      <h2>Say “Hey Eden”</h2>
      <p>{#if woken}That worked. Ask your question right after the sound.{:else}The sun above moves with your voice when I have heard you. In other apps it appears at the top of the screen. You can also hold Ctrl+Win+H and speak.{/if}</p>
    </li>
  </ol>
  <button class={hasKey ? "gold" : "plain"} onclick={finish}>{hasKey ? "Start using Eden" : "Skip for now"}</button>
</div>

<style>
  .page { padding-top: 44px; }
  .page :global(.sun) { width: 132px; height: 132px; margin: 0 0 26px -8px; }
  h1 { font-size: 48px; }
  .lead { font-size: 20px; margin-top: 6px; }
  ol { list-style: none; padding: 0; margin: 36px 0 12px; counter-reset: step; }
  li { counter-increment: step; position: relative; padding: 0 0 36px 60px; }
  li::before {
    content: counter(step);
    position: absolute;
    left: 0;
    top: -4px;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--eden-surface);
    font-weight: var(--eden-weight-title);
  }
  li.done::before { content: "✓" / "Done"; background: var(--eden-accent); color: var(--eden-on-accent); }
  .page h2 { margin: 0 0 4px; line-height: 32px; }
  .card { background: var(--eden-surface); border-radius: var(--eden-radius-m); padding: 20px 24px 24px; margin-top: 18px; }
  .card :global(input) { background: var(--eden-bg); }
  .meter { height: 12px; border-radius: var(--eden-radius-pill); background: var(--eden-surface); overflow: hidden; margin: 16px 0 12px; max-width: 420px; }
  .meter span { display: block; height: 100%; border-radius: inherit; background: var(--eden-accent); transition: width 0.1s linear; }
</style>
