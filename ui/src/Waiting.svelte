<script lang="ts">
  // What the user has written while Eden is working.
  import { eden, invoke, working } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { CROSS } from "./icons";
</script>

{#if eden.waiting.length}
  <ul aria-label="Messages that wait">
    {#each eden.waiting as message (message.id)}
      <li>
        <span class="text" dir="auto" title={message.text}>{message.text || "Files"}</span>
        <span class="when">{message.soon ? "Eden reads this next" : working() ? "Waits its turn" : "Not sent yet"}</span>
        {#if !message.soon}<button class="now" title={working() ? "Tell Eden now, without stopping the work" : undefined} onclick={() => invoke("send_now", { id: message.id })}>Send now</button>{/if}
        <button class="gone" aria-label="Take back “{message.text}”" title="Take it back" onclick={() => invoke("unsend", { id: message.id })}><Icon path={CROSS} /></button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  ul { list-style: none; padding: 0; margin: 0 0 8px; display: grid; gap: 6px; }
  li { display: flex; align-items: center; gap: 12px; min-height: 44px; padding: 0 6px 0 20px; border: 2px solid var(--line); border-radius: 22px; }
  .text { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .when { flex: none; color: var(--eden-muted); }
  button { border-radius: var(--eden-radius-pill); }
  button:hover { background: var(--eden-surface); }
  .now { min-height: 32px; padding: 0 12px; font-weight: var(--eden-weight-label); }
  .gone { display: grid; place-items: center; width: 34px; height: 34px; flex: none; }
  .gone :global(svg) { width: 18px; height: 18px; }
  @media (max-width: 560px) { .when { display: none; } }
</style>
