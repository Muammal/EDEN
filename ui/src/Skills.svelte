<script lang="ts">
  import { onMount } from "svelte";
  import { eden, invoke, openChat, type Skill } from "./eden.svelte";

  let skills = $state<Skill[]>([]);
  let search = $state("");
  let error = $state("");
  /** The skill that is being written, or null. */
  let draft = $state<{ id: string; name: string; about: string; text: string } | null>(null);
  let sure = $state<string | null>(null);

  const groups = $derived.by(() => {
    const wanted = search.toLowerCase().split(/\s+/).filter(Boolean);
    const fits = skills.filter((s) => wanted.every((w) => `${s.name} ${s.about} ${s.group}`.toLowerCase().includes(w)));
    return [...new Set(fits.map((s) => s.group))].map((name) => ({ name, skills: fits.filter((s) => s.group === name) }));
  });

  async function load() {
    skills = await invoke<Skill[]>("skills");
  }
  onMount(load);

  async function act(command: string, args: Record<string, unknown>) {
    error = "";
    try {
      await invoke(command, args);
      return true;
    } catch (why) {
      error = `That did not work: ${why}.`;
      return false;
    } finally {
      load();
    }
  }

  function use(skill: Skill) {
    eden.skill = skill;
    openChat(null);
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (draft && (await act("write_skill", { ...draft }))) draft = null;
  }

  async function remove(id: string) {
    if (sure !== id) {
      sure = id;
      return;
    }
    sure = null;
    await act("remove_skill", { id });
  }
</script>

<div class="page">
  <header>
    <h1>Skills</h1>
    {#if !draft}<button class="plain" onclick={() => (draft = { id: "", name: "", about: "", text: "" })}>Write your own</button>{/if}
  </header>
  <p>A skill tells Eden how to do one kind of task well. Use one now, or switch it on so that Eden picks it by itself, also when you speak.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if draft}
    <form class="draft" onsubmit={save}>
      <label>Name <input type="text" bind:value={draft.name} maxlength="40" placeholder="Weekly report" /></label>
      <label>When to use it <input type="text" bind:value={draft.about} maxlength="120" placeholder="Turns my notes into a report for my team" /></label>
      <label>What Eden should do <textarea bind:value={draft.text} maxlength="4000" rows="6" placeholder="Begin with the three most important results. Then…"></textarea></label>
      <div class="row">
        <button class="gold" disabled={!draft.name.trim() || !draft.text.trim()}>Save</button>
        <button type="button" class="plain" onclick={() => (draft = null)}>Cancel</button>
      </div>
    </form>
  {:else}
    <input class="search" type="search" bind:value={search} placeholder="Search skills" aria-label="Search skills" />
    {#each groups as group (group.name)}
      <h2>{group.name}</h2>
      <ul>
        {#each group.skills as skill (skill.id)}
          <li>
            <span class="what"><strong>{skill.name}</strong><span class="about">{skill.about}</span></span>
            {#if skill.own}
              <button class="link" onclick={() => (draft = { id: skill.id, name: skill.name, about: skill.about, text: skill.text })} aria-label={`Change “${skill.name}”`}>Change</button>
              <button class="link" onclick={() => remove(skill.id)} onblur={() => (sure = null)} aria-label={`Delete “${skill.name}”`}>{sure === skill.id ? "Really delete it?" : "Delete"}</button>
            {/if}
            <label class="switch"><input type="checkbox" role="switch" checked={skill.on} onchange={(e) => act("switch_skill", { id: skill.id, on: e.currentTarget.checked })} aria-label={`Eden may use “${skill.name}” by itself`} /><span>{skill.on ? "On" : "Off"}</span></label>
            <button class="plain use" onclick={() => use(skill)} aria-label={`Use “${skill.name}” now`}>Use</button>
          </li>
        {/each}
      </ul>
    {:else}
      {#if skills.length}<p class="none">No skill fits “{search}”. You can write your own.</p>{/if}
    {/each}
  {/if}
</div>

<style>
  .search { width: 100%; margin-top: 20px; }
  .error { margin-top: 16px; }
  .page ul li { align-items: center; }
  .what { flex: 1; min-width: 0; }
  .about { display: block; color: var(--eden-muted); }
  .use { min-height: 42px; padding: 0 20px; }
  .switch { display: flex; align-items: center; gap: 10px; cursor: pointer; }
  .switch span { width: 28px; }
  .switch input {
    appearance: none;
    flex: none;
    width: 46px;
    min-height: 28px;
    height: 28px;
    padding: 0;
    border-radius: 14px;
    background: var(--eden-surface);
    border: 2px solid var(--eden-muted);
    position: relative;
    cursor: pointer;
    transition: background var(--eden-fast);
  }
  .switch input::before {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--eden-muted);
    transition: transform var(--eden-fast);
  }
  .switch input:checked { background: var(--eden-color-gold); border-color: var(--eden-color-gold); }
  .switch input:checked::before { background: var(--eden-color-night); transform: translateX(18px); }
  .draft { display: grid; gap: 16px; margin-top: 20px; }
  .draft label { display: grid; gap: 6px; font-weight: var(--eden-weight-label); }
  .draft input, .draft textarea { font-weight: var(--eden-weight-body); width: 100%; }
  .draft textarea { padding: 12px 18px; border: 0; border-radius: var(--eden-radius-s); background: var(--eden-surface); resize: vertical; line-height: 1.5; }
  .draft textarea::placeholder { color: var(--eden-muted); opacity: 1; }
  .row { display: flex; gap: 10px; }
  .none { margin-top: 24px; }
  @media (max-width: 640px) { li { flex-wrap: wrap; } .what { flex-basis: 100%; } }
</style>
