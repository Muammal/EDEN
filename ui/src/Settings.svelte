<script lang="ts">
  import { eden, invoke, setTheme, type Choices } from "./eden.svelte";
  import Pick from "./Pick.svelte";

  let error = $state("");
  let saved = $state("");
  let timer = 0;

  /** Everything is saved as soon as it is chosen, or once a box is left. */
  async function set(change: Partial<Choices>) {
    if (!eden.choices) return;
    const choices = { ...$state.snapshot(eden.choices), ...change };
    eden.choices = choices;
    error = "";
    try {
      eden.choices = await invoke<Choices>("choose", { choices });
      saved = "Saved";
      clearTimeout(timer);
      timer = window.setTimeout(() => (saved = ""), 2500);
    } catch (why) {
      saved = "";
      error = `Not saved: ${why}.`;
      eden.choices = await invoke<Choices>("choices");
    }
  }

  const switches: { key: "island" | "sounds" | "speak_reminders"; name: string; about: string }[] = [
    { key: "island", name: "Sun at the top of the screen", about: "Shows while you talk with Eden, and opens for search results" },
    { key: "sounds", name: "Sounds", about: "When Eden wakes up, has heard you, or reminds you" },
    { key: "speak_reminders", name: "Say reminders aloud", about: "Off, or while you are in a call, Eden only shows them" },
  ];

  type Hotkey = { what: "talk" | "mute" | "selection"; keys: string; ready: boolean };
  let hotkeys = $state<Hotkey[]>([]);
  invoke<Hotkey[]>("hotkeys").then((all) => (hotkeys = all));
  const does = {
    talk: { name: "Talk without “Hey Eden”", about: "Hold the keys while you talk" },
    mute: { name: "Microphone on or off", about: "Press once to mute Eden, and again to unmute" },
    selection: { name: "Help with selected text", about: "Select text in any app, press the keys, and say “make this friendlier”, “translate this” or “explain this”. The text goes to your language model" },
  };

  const seconds = $derived.by(() => {
    const now = eden.choices?.follow_up_seconds ?? 6;
    const all = [...new Set([0, 4, 6, 10, 15, now])].sort((a, b) => a - b);
    return all.map((value) => ({ value, name: value ? `${value} seconds` : "Off" }));
  });
</script>

<div class="page">
  <header><h1>Settings</h1><span class="saved" role="status">{saved}</span></header>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if eden.choices}
    {const c = $derived(eden.choices)}
    <h2>About you</h2>
    <p>Eden uses this to talk to you and to fit its answers to you. It is saved on this computer, and goes to your language model with every request. Leave empty what you do not want to share.</p>
    <div class="fields">
      <label>What should Eden call you?<input type="text" value={c.name} maxlength="40" autocomplete="off" dir="auto" onchange={(e) => set({ name: e.currentTarget.value })} /></label>
      <label>Where do you live?<input type="text" value={c.home} maxlength="80" autocomplete="off" dir="auto" placeholder="For the weather, such as Berlin, Germany" onchange={(e) => set({ home: e.currentTarget.value })} /></label>
      <label class="wide">What should Eden know about you?<textarea rows="3" value={c.about_me} maxlength="600" dir="auto" placeholder="For example: I study medicine. Explain things simply, and use metric units." onchange={(e) => set({ about_me: e.currentTarget.value })}></textarea></label>
    </div>
    <Pick legend="How long should answers be?" options={[{ value: "short", name: "Short" }, { value: "normal", name: "Normal" }, { value: "long", name: "Detailed" }]} value={c.answers} choose={(answers) => set({ answers })} />

    <h2>Look</h2>
    <div class="group">
      <Pick legend="Theme" hint="The side bar and the start page are always dark." options={[{ value: "system", name: "Like Windows" }, { value: "light", name: "Light" }, { value: "dark", name: "Dark" }]} value={eden.theme} choose={setTheme} />
      <Pick legend="Text size" options={[{ value: 0.9, name: "Small" }, { value: 1, name: "Normal" }, { value: 1.15, name: "Large" }, { value: 1.3, name: "Very large" }]} value={Math.round(c.text_size * 100) / 100} choose={(text_size) => set({ text_size })} />
    </div>

    <h2>Talking and sounds</h2>
    <ul>
      {#each switches as { key, name, about } (key)}
        <li>
          <span class="what"><strong>{name}</strong><span class="hint">{about}</span></span>
          <label class="switch"><input type="checkbox" role="switch" checked={c[key]} onchange={(e) => set({ [key]: e.currentTarget.checked })} aria-label={name} /><span>{c[key] ? "On" : "Off"}</span></label>
        </li>
      {/each}
    </ul>
    <Pick legend="Keep listening after a reply" hint="So that you can answer without saying “Hey Eden”." options={seconds} value={c.follow_up_seconds} choose={(follow_up_seconds) => set({ follow_up_seconds })} />

    <h2 class="keys">Keys that work everywhere</h2>
    <ul>
      {#each hotkeys as { what, keys, ready } (what)}
        <li>
          <span class="what"><strong>{does[what].name}</strong><span class="hint">{does[what].about}{ready ? "" : ". Another program uses these keys, so they do nothing here. You can choose others in settings.toml"}.</span></span>
          <kbd>{keys.replaceAll("+", " + ")}</kbd>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .saved { color: var(--eden-muted); font-weight: var(--eden-weight-label); }
  .fields { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 16px; margin: 18px 0 24px; }
  .fields label { display: grid; gap: 6px; font-weight: var(--eden-weight-label); }
  .fields .wide { grid-column: 1 / -1; }
  .fields :is(input, textarea) { font-weight: var(--eden-weight-body); width: 100%; }
  textarea { padding: 12px 18px; border: 0; border-radius: var(--eden-radius-s); background: var(--eden-surface); resize: vertical; line-height: 1.5; }
  textarea::placeholder { color: var(--eden-muted); opacity: 1; }
  .group { display: grid; gap: 22px; margin-top: 14px; }
  ul { margin: 14px 0 22px; }
  .page ul li { align-items: center; }
  .keys { margin-top: 32px; }
  kbd { flex: none; font: inherit; font-weight: var(--eden-weight-label); background: var(--eden-surface); border-radius: 12px; padding: 6px 14px; }
  .hint { display: block; color: var(--eden-muted); }
</style>
