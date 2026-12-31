<script lang="ts">
  // Notes and lists. What is written is saved after a short pause.
  import { onDestroy } from "svelte";
  import { eden, invoke } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { LEFT, PLUS } from "./icons";

  type Note = { id: number; title: string; text: string; changed: number };

  let notes = $state<Note[] | null>(null);
  let open = $state<Note | null>(null);
  let error = $state("");
  let state = $state("");
  let sure = $state(false);
  let timer = 0;
  /** What is written here is not saved yet. */
  let dirty = false;

  async function load() {
    notes = await invoke<Note[]>("notes");
    // Eden may have added something to the open note meanwhile.
    const same = notes.find((n) => n.id === open?.id);
    if (open?.id && same && !dirty) open = { ...same };
  }
  $effect(() => {
    void eden.noted;
    load();
  });

  function changed() {
    [dirty, state] = [true, ""];
    clearTimeout(timer);
    timer = window.setTimeout(save, 700);
  }

  async function save() {
    clearTimeout(timer);
    if (!open || !dirty) return true;
    const { id, title, text } = $state.snapshot(open);
    // Nothing is worth keeping yet.
    if (!title.trim() && !text.trim()) return true;
    dirty = false;
    try {
      const saved = await invoke<Note>("save_note", { id, title: title.trim() || text.trim().split("\n")[0].slice(0, 40), text });
      if (open && open.id === id) open.id = saved.id;
      [state, error] = ["Saved", ""];
      return true;
    } catch (why) {
      dirty = true;
      error = `Not saved: ${why}.`;
      return false;
    }
  }
  onDestroy(save);

  async function close() {
    if (!(await save())) return;
    [open, state, sure] = [null, "", false];
    load();
  }

  async function remove() {
    if (!sure) return (sure = true);
    clearTimeout(timer);
    dirty = false;
    if (open?.id) await invoke("remove_note", { id: open.id });
    [open, sure] = [null, false];
    load();
  }

  const day = (n: Note) => new Date(n.changed * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short" });
</script>

{#if open}
  <div class="page writing">
    <header>
      <button class="icon" aria-label="Back to all notes" onclick={close}><Icon path={LEFT} /></button>
      <input class="title" type="text" bind:value={open.title} oninput={changed} maxlength="80" placeholder="Title" aria-label="Title" dir="auto" />
      <span class="hint" role="status">{state}</span>
      <button class="link" onclick={remove} onblur={() => (sure = false)}>{sure ? "Really delete it?" : "Delete"}</button>
    </header>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <textarea bind:value={open.text} oninput={changed} maxlength="20000" placeholder="Write here. For a list, put each thing on its own line." aria-label="Text" dir="auto"></textarea>
  </div>
{:else}
  <div class="page">
    <header><h1>Notes</h1><button class="gold new" onclick={() => (open = { id: 0, title: "", text: "", changed: 0 })}><Icon path={PLUS} />New note</button></header>
    <p>Notes and lists that you and Eden both write in. They stay on this computer. Eden only reads one to your language model when you ask about it.</p>
    {#if notes?.length}
      <div class="grid">
        {#each notes as note (note.id)}
          <button onclick={() => (open = { ...note })}>
            <strong dir="auto">{note.title}</strong>
            <span class="text" dir="auto">{note.text || "Empty"}</span>
            <time>{day(note)}</time>
          </button>
        {/each}
      </div>
    {:else if notes}
      <p class="none">No notes yet. Start one here, or say “add milk and eggs to my shopping list”.</p>
    {/if}
  </div>
{/if}

<style>
  .page > header { align-items: center; }
  .new { display: flex; align-items: center; gap: 8px; padding: 0 22px 0 16px; }
  .new :global(svg) { width: 20px; height: 20px; }
  .none { margin-top: 24px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 10px; margin-top: 24px; }
  .grid button { display: flex; flex-direction: column; gap: 6px; height: 190px; padding: 18px 20px; border-radius: 20px; background: var(--eden-surface); text-align: start; }
  .grid button:hover { outline: 3px solid var(--picked); outline-offset: -3px; }
  .grid strong { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; flex: none; }
  .text { flex: 1; min-height: 0; overflow: hidden; white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.45; }
  .writing { display: flex; flex-direction: column; gap: 10px; padding-bottom: 24px; }
  .writing header { gap: 10px; }
  .title { flex: 1; font-size: 26px; font-weight: var(--eden-weight-title); background: none; padding: 0 8px; min-height: 52px; }
  .hint { color: var(--eden-muted); }
  textarea { flex: 1; min-height: 200px; padding: 20px 24px; border: 0; border-radius: 24px; background: var(--eden-surface); resize: none; line-height: 1.7; }
  textarea::placeholder { color: var(--eden-muted); opacity: 1; }
</style>
