<script lang="ts" module>
  // Where the moving sun was last, so that it can travel to its new place when
  // the view changes. There is only ever one.
  let last: DOMRect | null = null;
  export function remember() {
    last = document.querySelector(".sun")?.getBoundingClientRect() ?? null;
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { disc, line, pose, ray, RAYS, WIDTH, type SunState } from "./identity/sun";

  let { state: mood, level = 0.6, progress = 0, rises = false }: { state: SunState; level?: number; progress?: number; rises?: boolean } = $props();

  let box: SVGSVGElement;
  let ring: SVGCircleElement;
  let core: SVGCircleElement;
  const lines: SVGLineElement[] = [];
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  let wake = () => {};

  onMount(() => {
    if (!still.matches) {
      const now = box.getBoundingClientRect();
      const ease = { duration: 460, easing: "cubic-bezier(.2, .9, .25, 1)" };
      if (last?.width && now.width) {
        const [x, y] = [last.x + last.width / 2 - now.x - now.width / 2, last.y + last.height / 2 - now.y - now.height / 2];
        const parent = box.closest(".shell");
        parent?.classList.add("open");
        box.animate([{ transform: `translate(${x}px, ${y}px) scale(${last.width / now.width})` }, { transform: "none" }], ease).onfinish = () => parent?.classList.remove("open");
      } else if (rises) {
        box.animate([{ transform: "translateY(100%)" }, { transform: "none" }], { ...ease, duration: 1100 });
      }
    }
    last = null;

    const len = Array<number>(RAYS).fill(rises ? WIDTH : 24);
    const op = Array<number>(RAYS).fill(1);
    let [radius, around, before, frame] = [48, 0, performance.now(), 0];

    function draw(now: number) {
      frame = 0;
      const quiet = still.matches;
      // Breathing is slow, so it needs few frames.
      if (!quiet && mood === "idle" && now - before < 40) return again();
      const k = quiet ? 1 : 1 - Math.exp(-Math.max(0, now - before) / 70);
      before = now;
      let moved = 0;
      const ease = (a: number, b: number) => ((moved = Math.max(moved, Math.abs(b - a))), a + (b - a) * k);
      lines.forEach((el, i) => {
        const to = quiet ? pose(mood, i, progress) : ray(mood, i, now / 1000, level, progress);
        len[i] = ease(len[i], to.len);
        op[i] = ease(op[i], to.op);
        for (const [name, value] of Object.entries(line(i, len[i]))) el.setAttribute(name, String(value));
        el.setAttribute("opacity", String(op[i]));
      });
      radius = ease(radius, disc(mood));
      around = ease(around, mood === "waiting" ? 1 : 0);
      core.setAttribute("r", String(radius));
      ring.setAttribute("opacity", String(mood === "waiting" && !quiet ? around * (0.65 + 0.35 * Math.sin((now / 1000) * 3)) : around));
      if (!quiet && (mood !== "working" || moved > 0.01)) again();
    }
    const again = () => (frame ||= requestAnimationFrame(draw));
    wake = again;
    again();
    still.addEventListener("change", again);
    return () => {
      cancelAnimationFrame(frame);
      still.removeEventListener("change", again);
    };
  });

  $effect(() => {
    void [mood, progress];
    wake();
  });
</script>

<svg class="sun" bind:this={box} viewBox="16 16 208 208" aria-hidden="true" stroke="currentColor">
  {#each { length: RAYS }, i}
    <line bind:this={lines[i]} stroke-width={WIDTH} stroke-linecap="round" {...line(i, 24)} />
  {/each}
  <circle bind:this={ring} cx="120" cy="120" r="48" fill="none" stroke-width="5" opacity="0" />
  <circle bind:this={core} cx="120" cy="120" r="48" fill="currentColor" stroke="none" />
</svg>

<style>
  .sun { display: block; flex: none; width: 36px; height: 36px; color: var(--eden-color-gold); overflow: visible; }
</style>
