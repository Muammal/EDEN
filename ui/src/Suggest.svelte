<script lang="ts">
  // The list above the message box, for "/" and "@". The focus stays in the box.
  import Icon from "./Icon.svelte";

  type Item = { icon: string; title: string; about: string };
  let { id, label, items, at = $bindable(0), pick }: { id: string; label: string; items: Item[]; at: number; pick: (i: number) => void } = $props();

  const near = (chosen: boolean) => (element: HTMLElement) => {
    if (chosen) element.scrollIntoView({ block: "nearest" });
  };
</script>

<ul {id} role="listbox" aria-label={label}>
  {#each items as item, i (i)}
    <!-- The box handles the keys. -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <li id="{id}-{i}" role="option" aria-selected={i === at} class={{ at: i === at }} {@attach near(i === at)} onpointermove={() => (at = i)} onpointerdown={(event) => event.preventDefault()} onclick={() => pick(i)}>
      <Icon path={item.icon} /><span class="title" dir="auto">{item.title}</span><span class="about" dir="auto">{item.about}</span>
    </li>
  {/each}
</ul>

<style>
  ul {
    position: absolute;
    left: 0;
    right: 0;
    bottom: calc(100% + 8px);
    z-index: 2;
    max-height: min(364px, 44vh);
    overflow-y: auto;
    margin: 0;
    padding: 6px;
    list-style: none;
    border: 2px solid var(--eden-color-honey);
    border-radius: 20px;
    background: var(--dark-surface);
    color: var(--eden-color-light);
  }
  li { display: flex; align-items: center; gap: 12px; min-height: 42px; padding: 0 14px; border-radius: 14px; cursor: pointer; }
  li.at { background: var(--eden-color-gold); color: var(--eden-color-night); }
  li :global(svg) { width: 21px; height: 21px; flex: none; }
  .title { flex: none; max-width: 60%; font-weight: var(--eden-weight-label); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .about { min-width: 0; color: var(--eden-color-sand); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .at .about { color: inherit; }
</style>
