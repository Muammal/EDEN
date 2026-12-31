<script lang="ts">
  // The dark capsule at the top: what Eden is doing, and the place where it
  // asks. It grows when needed and shrinks by itself.
  import { onMount } from "svelte";
  import Approval from "./Approval.svelte";
  import { eden, sunState } from "./eden.svelte";
  import Sun from "./Sun.svelte";

  let shell: HTMLElement;
  let inside: HTMLElement;

  const bars = [40, 75, 100, 55, 90, 65, 100, 45, 70];
  const label = $derived(
    eden.look === "listening" ? "" : eden.look === "muted" ? "Muted" : eden.look === "problem" ? eden.status
      : eden.step || (eden.look === "asking" ? "Needs you" : eden.look === "speaking" || eden.answer ? "Answering" : eden.look === "thinking" || eden.answer === "" ? "Thinking" : ""),
  );

  onMount(() => {
    const fit = () => {
      const [w, h] = [inside.offsetWidth, inside.offsetHeight];
      Object.assign(shell.style, { width: `${w}px`, height: `${h}px`, borderRadius: `${Math.min(h / 2, 32)}px` });
    };
    const watch = new ResizeObserver(fit);
    watch.observe(inside);
    fit();
    return () => watch.disconnect();
  });
</script>

<div class="island">
  <div class="shell" bind:this={shell}>
    <div class="inside" bind:this={inside}>
      {#if eden.ask}
        {#key eden.ask.id}<Approval id={eden.ask.id} question={eden.ask.question} number={eden.ask.number} />{/key}
      {:else}
        <div class={["row", { alone: !label && eden.look !== "listening" }]} role="status">
          <Sun state={sunState()} level={eden.level} />
          {#if eden.look === "listening"}
            <span class="wave" style:--level={eden.level} aria-label="Listening">
              {#each bars as height}<i style:height="{height}%"></i>{/each}
            </span>
          {:else if label}
            <span class="label">{label}</span>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  /* What is inside measures itself by the room beside the menu. */
  .island { flex: none; display: flex; justify-content: center; padding: 14px 64px; container-type: inline-size; }
  .shell {
    flex: none;
    position: relative;
    overflow: hidden;
    border-radius: 26px;
    background: light-dark(var(--eden-color-night), var(--eden-color-charcoal));
    color: var(--eden-color-light);
    transition: width var(--eden-morph) var(--eden-ease), height var(--eden-morph) var(--eden-ease), border-radius var(--eden-morph);
  }
  /* While the sun is on its way here from the home view. */
  .shell:global(.open) { overflow: visible; }
  .inside { position: absolute; top: 0; left: 50%; transform: translateX(-50%); width: max-content; max-width: min(560px, 100cqw + 96px); }
  .row { display: flex; align-items: center; gap: 14px; height: 52px; padding: 0 24px 0 16px; }
  .row.alone { padding: 0 34px; }
  .label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .wave { display: flex; align-items: center; gap: 5px; height: 32px; margin-left: 64px; }
  .wave i {
    width: 5px;
    border-radius: 3px;
    background: var(--eden-color-gold);
    transform: scaleY(calc(0.2 + 0.8 * var(--level)));
    transition: transform 120ms linear;
  }
</style>
