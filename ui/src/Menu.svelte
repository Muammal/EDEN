<script lang="ts">
  // A small menu that opens beside whatever it belongs to.
  import { tick, type Snippet } from "svelte";

  let { children, label, wide = false, onclosed }: { children: Snippet; label: string; wide?: boolean; onclosed?: () => void } = $props();
  let menu: HTMLElement;
  let [left, top, above] = [0, 0, false];
  /** Where the focus goes back to. */
  let from: HTMLElement | undefined;

  /** With `up`, the menu ends at `y` instead of beginning there. */
  export async function open(x: number, y: number, by: HTMLElement, up = false) {
    [left, top, above, from] = [x, y, up, by];
    await again();
  }

  /** What is in the menu has changed. */
  export async function again() {
    await tick();
    if (!menu.matches(":popover-open")) menu.showPopover();
    const y = above ? top - menu.offsetHeight : top;
    menu.style.left = `${Math.max(8, Math.min(left, innerWidth - menu.offsetWidth - 8))}px`;
    menu.style.top = `${Math.max(8, Math.min(y, innerHeight - menu.offsetHeight - 8))}px`;
    menu.querySelector("button")?.focus();
  }

  export function close() {
    menu.hidePopover();
  }

  function walk(event: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (event.key === "Escape") {
      // The browser closes the menu. What is around it stays.
      event.stopPropagation();
      from?.focus();
    }
    if (!step) return;
    event.preventDefault();
    const all = [...menu.querySelectorAll<HTMLButtonElement>("button:enabled")];
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    all[(at + step + all.length) % all.length].focus();
  }
</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class={["menu", { wide }]} popover="auto" role="menu" aria-label={label} bind:this={menu} onkeydown={walk} ontoggle={() => { if (!menu.matches(":popover-open")) onclosed?.(); }}>
  {@render children()}
</div>

<style>
  .menu {
    position: fixed;
    inset: auto;
    margin: 0;
    width: 256px;
    max-height: calc(100% - 16px);
    overflow-y: auto;
    padding: 6px;
    border: 2px solid var(--eden-color-honey);
    border-radius: 18px;
    background: var(--eden-color-charcoal);
    color: var(--eden-color-light);
  }
  .wide { width: min(320px, 100% - 16px); }
  .menu :global(button) { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 40px; padding: 0 12px; border-radius: 12px; text-align: left; }
  .menu :global(button:is(:hover, :focus-visible)) { background: var(--eden-color-night); }
  .menu :global(button:focus-visible) { outline-color: var(--eden-color-gold); outline-offset: -3px; }
  .menu :global(button.sure) { background: var(--eden-color-gold); color: var(--eden-color-night); font-weight: var(--eden-weight-label); }
  .menu :global(button span) { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .menu :global(svg) { width: 21px; height: 21px; flex: none; }
  .menu :global(p) { padding: 8px 12px; line-height: 1.45; color: var(--eden-color-sand); }
</style>
