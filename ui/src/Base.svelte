<script lang="ts">
  // The bases to choose from, each as a small picture of the window.
  import type { Base } from "./looks";

  let { of, legend, hint = "", bases, value, choose }: { of: "light" | "dark"; legend: string; hint?: string; bases: Base[]; value: string; choose: (look: string) => void } = $props();
  const id = $props.id();
</script>

<fieldset>
  <legend>{legend}</legend>
  {#if hint}<p>{hint}</p>{/if}
  <div class="all">
    {#each bases as base (base.look)}
      <label data-look={base.look} class={of}>
        <input type="radio" name={id} checked={base.look === value} onchange={() => choose(base.look)} />
        <span class="window" aria-hidden="true"><i class="menu"></i><i class="text"></i><i class="text short"></i><i class="mine"></i><i class="sun"></i></span>
        <strong>{base.name}</strong><small>{base.about}</small>
      </label>
    {/each}
  </div>
</fieldset>

<style>
  fieldset { border: 0; padding: 0; min-width: 0; }
  legend { font-weight: var(--eden-weight-label); padding: 0; }
  p, small { color: var(--eden-muted); }
  small { font-size: 14px; }
  .all { display: flex; flex-wrap: wrap; gap: 16px; margin-top: 10px; }
  label { position: relative; display: grid; line-height: 1.4; cursor: pointer; }
  input { position: absolute; inset: 0; opacity: 0; cursor: pointer; }
  .window { position: relative; width: 138px; height: 88px; margin-bottom: 8px; border-radius: var(--eden-radius-s); overflow: hidden; box-shadow: inset 0 0 0 2px var(--line); background: var(--light-bg); }
  .dark .window { background: var(--dark-bg); }
  label:hover .window { box-shadow: inset 0 0 0 3px var(--eden-color-gold); }
  label:has(:checked) .window { outline: 3px solid var(--picked); outline-offset: 2px; }
  label:has(:focus-visible) .window { outline: 3px solid var(--eden-focus); outline-offset: 5px; }
  i { position: absolute; border-radius: 4px; }
  .menu { inset: 2px auto 2px 2px; width: 34px; border-radius: 14px 0 0 14px; background: var(--dark-surface); }
  .light .menu { background: var(--dark-bg); }
  .text { left: 46px; top: 36px; width: 56px; height: 8px; background: var(--light-surface); }
  .dark .text { background: var(--dark-surface); }
  .short { top: 50px; width: 42px; }
  .mine { right: 12px; top: 14px; width: 38px; height: 12px; border-radius: 6px; background: var(--eden-color-sun); }
  .dark .mine { background: var(--eden-color-honey); }
  .sun { right: 12px; bottom: 12px; width: 16px; height: 16px; border-radius: 50%; background: var(--eden-color-gold); }
</style>
