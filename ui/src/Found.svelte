<script lang="ts">
  // What Eden has found on the web, in the open island: results with their
  // pictures, or only pictures.
  import { cameOut } from "./dates";
  import { eden, site, type Found } from "./eden.svelte";
  let { found }: { found: Found } = $props();
</script>

<ul class={["found", found.pictures ? `pictures n${found.cards.length}` : "results"]} aria-label={found.about}>
  {#each found.cards as card (card.url)}
    <li>
      <a href={card.url} title={found.pictures ? card.title : card.url} onclick={() => (eden.open = false)}>
        {#if card.picture}
          <img src={card.picture} alt={found.pictures ? card.title : ""} />
        {:else}
          <span class="letter" aria-hidden="true">{site(card.url)[0]}</span>
        {/if}
        {#if !found.pictures}
          <span class="words" dir="auto">
            <span class="title">{card.title}</span>
            <span class="site">{site(card.url)}{#if card.date}, {cameOut(card.date)}{/if}</span>
          </span>
        {/if}
      </a>
    </li>
  {/each}
</ul>

<style>
  ul { list-style: none; margin: 0; padding: 4px 16px 16px; }
  a { color: inherit; text-decoration: none; }
  a:focus-visible { outline-color: var(--eden-color-gold); }
  img, .letter { display: block; border-radius: 12px; object-fit: cover; }

  .results { display: grid; gap: 12px; }
  .results a { display: grid; grid-template-columns: 48px minmax(0, 1fr); gap: 14px; align-items: center; border-radius: 12px; }
  .results :is(img, .letter) { width: 48px; height: 48px; }
  .letter {
    display: grid;
    place-items: center;
    background: var(--on-panel);
    color: var(--eden-color-gold);
    font-size: 22px;
    font-weight: var(--eden-weight-title);
    text-transform: uppercase;
  }
  .words { display: grid; line-height: 24px; }
  .words span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .title { font-weight: var(--eden-weight-label); }
  .site { color: var(--eden-color-sun); }
  a:hover .title { text-decoration: underline; text-underline-offset: 4px; }

  /* The first of three pictures is the largest. */
  .pictures { display: grid; gap: 8px; grid-auto-rows: 240px; }
  .pictures :is(li, a, img) { height: 100%; width: 100%; min-width: 0; min-height: 0; display: block; }
  .n2 { grid-template-columns: 1fr 1fr; grid-auto-rows: 190px; }
  .n3 { grid-template-columns: 2fr 1fr; grid-auto-rows: 100px; }
  .n3 li:first-child { grid-row: span 2; }
  .pictures a:hover img { outline: 3px solid var(--eden-color-gold); outline-offset: -3px; }
</style>
