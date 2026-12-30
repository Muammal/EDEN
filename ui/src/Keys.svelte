<script lang="ts">
  import { onMount } from "svelte";
  import { eden, loadKeys } from "./eden.svelte";
  import KeyForm from "./KeyForm.svelte";

  const services = [
    { id: "groq", name: "Groq", about: "Eden’s main language model. This key alone is enough." },
    { id: "gemini", name: "Gemini", about: "Takes over when Groq’s free limit is used up. On the free plan, Google may use your messages to improve its products." },
    { id: "tavily", name: "Tavily", about: "Better web search, with 1,000 free searches a month. Without it, Eden searches with DuckDuckGo." },
  ];
  let saved = $state<string[]>([]);

  async function refresh() {
    saved = (await loadKeys()).filter((k) => k.saved).map((k) => k.id);
  }
  onMount(refresh);
</script>

<div class="page">
  <h1>API keys</h1>
  <p>A key connects Eden to a service through your own free account. Create one, paste it here and save.</p>
  <div class="services">
    {#each services as service (service.id)}
      <section><KeyForm {...service} saved={saved.includes(service.id)} changed={refresh} /></section>
    {/each}
  </div>
  <p class="small">Keys are kept in the Windows Credential Manager. Your voice never leaves this computer. The words you say or type go to the language model, and search words go to the search service.</p>
  <button class="gold back" onclick={() => (eden.view = "chat")}>Back to chat</button>
</div>

<style>
  .page { overflow-y: auto; padding: 44px max(24px, 50% - 300px) 40px; }
  h1 { font: 400 32px/1.2 var(--serif); letter-spacing: -0.01em; margin-bottom: 8px; }
  p { color: var(--soft); max-width: 62ch; }
  .services { margin-top: 24px; }
  section { border-top: 1px solid var(--line); padding: 20px 0; }
  .small { font-size: 13px; border-top: 1px solid var(--line); padding-top: 18px; max-width: none; }
  .back { margin-top: 20px; }
</style>
