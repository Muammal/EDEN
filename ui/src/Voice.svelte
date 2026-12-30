<script lang="ts">
  import { onMount } from "svelte";
  import { eden, invoke } from "./eden.svelte";

  // The words come from measuring pitch, pace and melody; "Top rated" is the
  // makers' own grade.
  const groups = [
    {
      name: "Women",
      voices: [
        { id: "af_heart", name: "Heart", about: "American, bright and natural", top: true },
        { id: "af_bella", name: "Bella", about: "American, bright and even", top: true },
        { id: "af_sarah", name: "Sarah", about: "American, bright and lively" },
        { id: "af_aoede", name: "Aoede", about: "American, balanced" },
        { id: "af_nova", name: "Nova", about: "American, lower and clear" },
        { id: "af_kore", name: "Kore", about: "American, lower and lively" },
        { id: "af_nicole", name: "Nicole", about: "American, slow and soft, almost a whisper" },
        { id: "bf_emma", name: "Emma", about: "British, calm" },
        { id: "bf_isabella", name: "Isabella", about: "British, bright and calm" },
      ],
    },
    {
      name: "Men",
      voices: [
        { id: "am_michael", name: "Michael", about: "American, deep" },
        { id: "am_puck", name: "Puck", about: "American, deep and lively" },
        { id: "am_fenrir", name: "Fenrir", about: "American, lively" },
        { id: "bm_george", name: "George", about: "British, even" },
        { id: "bm_fable", name: "Fable", about: "British, a storyteller’s melody" },
      ],
    },
  ];

  let chosen = $state("");
  let speed = $state(1);
  let error = $state("");

  onMount(async () => ([chosen, speed] = await invoke<[string, number]>("voice")));

  async function choose(id: string) {
    chosen = id;
    error = "";
    try {
      await invoke("choose_voice", { voice: id, speed });
    } catch (why) {
      error = `That did not work: ${why}.`;
    }
  }

  const pace = $derived(speed < 0.98 ? "Slower" : speed > 1.02 ? "Faster" : "Normal");
  const hint = $derived(eden.look === "speaking" ? "Speaking" : eden.look === "thinking" ? "Getting ready" : "");
</script>

<div class="page">
  <header><h1>Voice</h1></header>
  <p>Choose a voice to hear it. Eden speaks with it from then on. The voices are made on this computer, so what Eden says is not sent anywhere to be spoken.</p>
  {#each groups as group (group.name)}
    <h2 id={group.name}>{group.name}</h2>
    <div class="voices" role="group" aria-labelledby={group.name}>
      {#each group.voices as voice (voice.id)}
        <button class={{ chosen: chosen === voice.id }} aria-pressed={chosen === voice.id} onclick={() => choose(voice.id)}>
          <span class="top"><strong>{voice.name}</strong>{#if voice.top}<span class="badge">Top rated</span>{/if}</span>
          <span class="about">{chosen === voice.id && hint ? hint : voice.about}</span>
        </button>
      {/each}
    </div>
  {/each}
  <h2>Pace</h2>
  <div class="pace">
    <input type="range" min="0.8" max="1.25" step="0.05" bind:value={speed} onchange={() => choose(chosen)} aria-label="Pace" aria-valuetext={pace} />
    <span>{pace}</span>
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  .voices { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 10px; margin-top: 14px; }
  button { text-align: left; border-radius: var(--eden-radius-s); padding: 14px 18px; display: flex; flex-direction: column; gap: 2px; background: var(--eden-surface); transition: background var(--eden-fast); }
  button:hover { outline: 3px solid var(--picked); outline-offset: -3px; }
  button.chosen { background: var(--picked); color: var(--on-picked); }
  .top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  strong { font-size: 18px; }
  .about { line-height: 1.45; }
  .badge { color: var(--eden-muted); font-weight: var(--eden-weight-label); }
  .chosen .badge { color: light-dark(var(--eden-color-sun), var(--eden-color-night)); }
  .pace { display: flex; align-items: center; gap: 18px; margin-top: 10px; }
  .pace input { flex: 0 1 300px; padding: 0; background: none; }
</style>
