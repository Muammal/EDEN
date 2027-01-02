<script lang="ts">
  import { cameOut } from "./dates";
  import { eden, site, type Source } from "./eden.svelte";
  let { sources }: { sources: Source[] } = $props();
</script>

<aside aria-label="Sources">
  <header>
    <h2>Sources</h2>
    <button class="icon" aria-label="Close sources" onclick={() => (eden.panel = null)}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="m6 6 12 12M18 6 6 18" /></svg>
    </button>
  </header>
  <ol>
    {#each sources as source, i (source.url + source.title)}
      <li>
        <a href={source.url} title={source.url}>
          <span class="site"><b>{i + 1}</b>{site(source.url)}{#if source.date}, {cameOut(source.date)}{/if}</span>
          <span class="title">{source.title}</span>
        </a>
        <p>{source.text}</p>
      </li>
    {/each}
  </ol>
</aside>

<style>
  aside { width: 340px; flex: none; background: var(--eden-surface); overflow-y: auto; padding: 18px 24px; }
  header { display: flex; align-items: center; justify-content: space-between; margin-right: -12px; }
  .icon:hover { background: var(--eden-bg); }
  ol { list-style: none; padding: 0; }
  li { padding: 16px 0; border-bottom: 2px solid var(--eden-bg); }
  li:last-child { border: 0; }
  a { text-decoration: none; color: inherit; display: block; }
  a:hover .title { text-decoration: underline; text-underline-offset: 4px; }
  .site { display: block; color: var(--eden-muted); }
  b { display: inline-block; min-width: 24px; margin-right: 8px; padding: 0 6px; border-radius: var(--eden-radius-pill); background: var(--eden-highlight); color: var(--eden-text); font-weight: var(--eden-weight-label); text-align: center; }
  .title { font-weight: var(--eden-weight-label); line-height: 1.4; }
  p { margin-top: 5px; display: -webkit-box; -webkit-line-clamp: 4; line-clamp: 4; -webkit-box-orient: vertical; overflow: hidden; }
  @media (max-width: 1000px) { aside { position: absolute; inset: 0 0 0 auto; z-index: 2; } }
</style>
