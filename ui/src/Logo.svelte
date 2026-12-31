<script lang="ts">
  import { logos } from "./logos";

  let { of, name = "" }: { of: string; name?: string } = $props();
</script>

{#if logos[of]}
  <svg class="logo" viewBox="0 0 24 24" fill="currentColor" fill-rule="evenodd" aria-hidden="true">{#each logos[of] as d (d)}<path {d} />{/each}</svg>
{:else}
  <span class="logo" aria-hidden="true">{name.charAt(0)}</span>
{/if}

<style>
  .logo { width: 24px; height: 24px; flex: none; }
  span { display: grid; place-items: center; font-size: 20px; font-weight: var(--eden-weight-title); line-height: 1; }
</style>
