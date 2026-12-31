<script lang="ts" generics="T extends string | number">
  // One of a few answers, side by side.
  let { legend, hint = "", options, value, choose }: { legend: string; hint?: string; options: { value: T; name: string }[]; value: T; choose: (value: T) => void } = $props();
  const id = $props.id();
</script>

<fieldset>
  <legend>{legend}</legend>
  {#if hint}<p>{hint}</p>{/if}
  <div>
    {#each options as option (option.value)}
      <label class={{ chosen: option.value === value }}><input type="radio" name={id} checked={option.value === value} onchange={() => choose(option.value)} />{option.name}</label>
    {/each}
  </div>
</fieldset>

<style>
  fieldset { border: 0; padding: 0; min-width: 0; }
  legend { font-weight: var(--eden-weight-label); padding: 0; }
  p { color: var(--eden-muted); }
  div { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; }
  label { position: relative; display: flex; align-items: center; min-height: 44px; padding: 0 20px; border-radius: var(--eden-radius-pill); background: var(--eden-surface); cursor: pointer; transition: background var(--eden-fast); }
  label:hover { outline: 3px solid var(--picked); outline-offset: -3px; }
  .chosen { background: var(--picked); color: var(--on-picked); font-weight: var(--eden-weight-label); }
  label:has(:focus-visible) { outline: 3px solid var(--eden-focus); outline-offset: 2px; }
  input { position: absolute; inset: 0; opacity: 0; cursor: pointer; }
</style>
