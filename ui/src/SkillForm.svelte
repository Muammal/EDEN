<script lang="ts">
  // Writes a skill of the user's own, or changes one.
  import { invoke } from "./eden.svelte";
  import { loadSkills } from "./lists.svelte";

  type Draft = { id: string; name: string; about: string; text: string };
  let { draft = $bindable(), done }: { draft: Draft; done: (id: string | null) => void } = $props();
  let error = $state("");
  let busy = $state(false);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    [busy, error] = [true, ""];
    try {
      const id = await invoke<string>("write_skill", { ...draft });
      await loadSkills();
      done(id);
    } catch (why) {
      error = `Not saved: ${why}.`;
    }
    busy = false;
  }

  const first = (box: HTMLInputElement) => box.focus();
</script>

<form onsubmit={save}>
  <h1>{draft.id ? "Edit the skill" : "Write a skill"}</h1>
  <label>Name <input type="text" bind:value={draft.name} maxlength="40" placeholder="Weekly report" {@attach first} /></label>
  <label>When to use it <input type="text" bind:value={draft.about} maxlength="120" placeholder="Turns my notes into a report for my team" /></label>
  <label>What Eden should do <textarea bind:value={draft.text} maxlength="4000" rows="10" placeholder="Begin with the three most important results. Then…"></textarea></label>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="row">
    <button class="gold" disabled={busy || !draft.name.trim() || !draft.text.trim()}>Save</button>
    <button type="button" class="plain" onclick={() => done(null)}>Cancel</button>
  </div>
</form>

<style>
  form { display: grid; gap: 16px; }
  h1 { font-size: 26px; }
  label { display: grid; gap: 6px; font-weight: var(--eden-weight-label); }
  input, textarea { font-weight: var(--eden-weight-body); width: 100%; }
  textarea { padding: 12px 18px; border: 0; border-radius: var(--eden-radius-s); background: var(--eden-surface); resize: vertical; line-height: 1.5; }
  textarea::placeholder { color: var(--eden-muted); opacity: 1; }
  .row { display: flex; gap: 10px; }
</style>
