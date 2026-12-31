<script module lang="ts">
  import type { Page } from "./eden.svelte";

  /** The pages under "Settings". */
  export const settings: { page: Page; name: string }[] = [
    { page: "settings", name: "You and Eden" },
    { page: "plugins", name: "Plugins" },
    { page: "connectors", name: "Connectors" },
    { page: "voice", name: "Voice" },
    { page: "local", name: "Local models" },
    { page: "keys", name: "API services" },
    { page: "about", name: "Backup and about" },
  ];
</script>

<script lang="ts">
  import { eden } from "./eden.svelte";
</script>

<nav aria-label="Settings">
  {#each settings as { page, name } (page)}
    <button class={{ here: eden.view === page }} aria-current={eden.view === page ? "page" : undefined} onclick={() => (eden.view = page)}>{name}</button>
  {/each}
</nav>

<style>
  nav { display: flex; flex-wrap: wrap; gap: 4px; padding: 4px max(12px, 50% - 342px) 8px; }
  button { min-height: 40px; padding: 0 14px; border-radius: var(--eden-radius-pill); transition: background var(--eden-fast); }
  button:hover { background: var(--eden-surface); }
  .here, .here:hover { background: var(--picked); color: var(--on-picked); font-weight: var(--eden-weight-label); }
</style>
