<script lang="ts">
  import { eden, site, type Source } from "./eden.svelte";
  let { sources }: { sources: Source[] } = $props();
</script>

<aside aria-label="Sources">
  <header>
    <h2>Sources</h2>
    <button class="icon" aria-label="Close sources" onclick={() => (eden.panel = null)}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="m6 6 12 12M18 6 6 18" /></svg>
    </button>
  </header>
  <ol>
    {#each sources as source (source.url + source.title)}
      <li>
        <a href={source.url} title={source.url}>
          <span class="site">{site(source.url)}</span>
          <span class="title">{source.title}</span>
        </a>
        <p>{source.text}</p>
      </li>
    {/each}
  </ol>
</aside>

<style>
  aside { width: 312px; flex: none; border-left: 1px solid var(--line); background: var(--side); overflow-y: auto; padding: 14px 18px; }
  header { display: flex; align-items: center; justify-content: space-between; margin-right: -8px; }
  h2 { font: 500 19px/1.2 var(--serif); }
  ol { list-style: none; padding: 0; }
  li { padding: 14px 0; border-bottom: 1px solid var(--line); }
  li:last-child { border: 0; }
  a { text-decoration: none; color: inherit; display: block; }
  a:hover .title { text-decoration: underline; text-underline-offset: 3px; }
  .site { display: block; font-size: 12.5px; color: var(--soft); }
  .title { font-weight: 600; color: var(--gold-text); line-height: 1.35; }
  p { font-size: 13px; color: var(--soft); margin-top: 5px; display: -webkit-box; -webkit-line-clamp: 4; line-clamp: 4; -webkit-box-orient: vertical; overflow: hidden; }
  @media (max-width: 900px) { aside { position: absolute; inset: 0 0 0 auto; z-index: 2; box-shadow: 0 0 40px #0005; } }
</style>
