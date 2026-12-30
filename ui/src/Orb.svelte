<script lang="ts">
  import type { Look } from "./eden.svelte";
  let { look = "waiting", size = 22 }: { look?: Look; size?: number } = $props();
</script>

<span class="orb {look}" style:--size="{size}px" aria-hidden="true"></span>

<style>
  .orb {
    display: inline-block;
    flex: none;
    position: relative;
    width: var(--size);
    height: var(--size);
    border-radius: 50%;
    background: radial-gradient(circle at 33% 28%, #ffeeb8, #e6b64a 42%, #a87416 82%, #8a5b0c);
    box-shadow: 0 0 calc(var(--size) * 0.45) color-mix(in srgb, #e0b44a 45%, transparent);
  }
  .listening { animation: breathe 1.6s ease-in-out infinite; }
  .speaking { animation: talk 0.9s ease-in-out infinite; }
  .thinking::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: 50%;
    background: conic-gradient(transparent 55%, #fffbe9);
    mask: radial-gradient(closest-side, transparent 78%, #000 80%);
    animation: turn 1.1s linear infinite;
  }
  .muted { filter: grayscale(1); opacity: 0.6; }
  .problem { filter: hue-rotate(-32deg) saturate(1.5); }
  @keyframes breathe { 50% { transform: scale(1.14); } }
  @keyframes talk { 25% { transform: scale(1.1); } 55% { transform: scale(0.97); } 80% { transform: scale(1.06); } }
  @keyframes turn { to { transform: rotate(1turn); } }
</style>
