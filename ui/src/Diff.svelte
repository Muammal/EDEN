<script lang="ts">
  // What changes in a file, line by line. New and old differ by their sign, and
  // not by colour alone.
  let { text }: { text: string } = $props();
  const signs: Record<string, string> = { "+ ": "+", "- ": "−" };
  const lines = $derived(text.split("\n").map((line) => {
    const start = line.slice(0, 2);
    return { sign: signs[start] ?? "", text: start in signs || start === "  " ? line.slice(2) : line };
  }));
</script>

<div class="diff" dir="ltr">
  {#each lines as line, i (i)}
    <div class={{ added: line.sign === "+", gone: line.sign === "−" }}>
      <span class="sign">{line.sign}</span><span dir="auto">{line.text}</span>
    </div>
  {/each}
</div>

<style>
  .diff { font: 14px/1.6 "Cascadia Code", Consolas, monospace; white-space: pre-wrap; overflow-wrap: anywhere; }
  .diff > div { display: grid; grid-template-columns: 22px minmax(0, 1fr); min-height: 1.6em; padding: 0 8px; border-radius: 6px; }
  .sign { user-select: none; font-weight: 700; }
  .added { background: var(--eden-highlight); }
  .gone { opacity: 0.75; }
  .gone span:last-child { text-decoration: line-through; }
</style>
