<script lang="ts">
  // The saved chats: pinned ones, then the user's chat folders, then the rest
  // by date. Every chat and folder has a menu.
  import { eden, invoke, loadChats, newChatIn, type Chat, type ChatFolder } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { BIN, CROSS, FOLDER, NEW_FOLDER, PEN, PIN, PLUS } from "./icons";
  import Menu from "./Menu.svelte";

  let { open, close }: { open: (id: number) => void; close: () => void } = $props();
  type Thing = { chat: Chat; folder?: undefined } | { folder: ChatFolder; chat?: undefined };
  let menu: Menu;
  /** Whose menu is open. */
  let chosen = $state<Thing | null>(null);
  let moving = $state(false);
  let sure = $state(false);
  /** What gets a name. Without an id it is a new folder, for `chat` if there is one. */
  let naming = $state<{ kind: "chat" | "folder"; id?: number; name: string; chat?: number } | null>(null);
  let shut = $state<number[]>(JSON.parse(localStorage.getItem("shut") ?? "[]"));
  $effect(() => localStorage.setItem("shut", JSON.stringify(shut)));
  /** The folder that a chat is being dragged over. 0 stands for none. */
  let over = $state<number | null>(null);
  const DRAG = "application/x-eden-chat";

  const pinned = $derived(eden.chats.filter((chat) => chat.pinned));
  const inside = (folder: number) => eden.chats.filter((chat) => !chat.pinned && chat.folder === folder);
  const byDate = $derived.by(() => {
    const midnight = new Date().setHours(0, 0, 0, 0) / 1000;
    const day = 86400;
    const names = ["Today", "Yesterday", "Last 7 days", "Earlier"];
    const found: Chat[][] = [[], [], [], []];
    for (const chat of eden.chats.filter((chat) => !chat.pinned && chat.folder === null)) {
      const age = midnight - chat.updated;
      found[age <= 0 ? 0 : age <= day ? 1 : age <= 7 * day ? 2 : 3].push(chat);
    }
    return names.map((name, i) => ({ name, chats: found[i] })).filter((g) => g.chats.length);
  });

  export function newFolder(chat?: number) {
    naming = { kind: "folder", name: "", chat };
  }

  function choose(thing: Thing, event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
    const by = event.currentTarget as HTMLElement;
    const { left, bottom } = by.getBoundingClientRect();
    [chosen, moving, sure] = [thing, false, false];
    if (event.type === "contextmenu") menu.open(event.clientX, event.clientY, by);
    else menu.open(left, bottom + 4, by);
  }

  async function act(command: string, args: Record<string, unknown>) {
    menu.close();
    await invoke(command, args);
    loadChats();
  }

  function rename(thing: Thing) {
    menu.close();
    naming = thing.chat ? { kind: "chat", id: thing.chat.id, name: thing.chat.title } : { kind: "folder", id: thing.folder.id, name: thing.folder.name };
  }

  function remove(command: string, id: number) {
    if (sure) act(command, { id });
    else sure = true;
  }

  function toggle(id: number) {
    shut = shut.includes(id) ? shut.filter((other) => other !== id) : [...shut, id];
  }

  async function named(keep: boolean) {
    const done = naming;
    naming = null;
    const name = done?.name.trim();
    if (!done || !keep || !name) return;
    if (done.id === undefined) {
      const folder = await invoke<number>("add_chat_folder", { name });
      if (done.chat !== undefined) await invoke("move_chat", { id: done.chat, folder });
    } else {
      const old = eden.chats.find((chat) => done.kind === "chat" && chat.id === done.id);
      if (old) old.title = name;
      await invoke(done.kind === "chat" ? "rename_chat" : "rename_chat_folder", { id: done.id, name });
    }
    loadChats();
  }

  function namingKeys(event: KeyboardEvent) {
    // Enter also ends a word in some languages.
    if (event.isComposing) return;
    if (event.key === "Escape") event.stopPropagation();
    if (event.key === "Enter" || event.key === "Escape") named(event.key === "Enter");
  }

  const ready = (box: HTMLInputElement) => {
    box.focus();
    box.select();
    box.scrollIntoView({ block: "nearest" });
  };

  function dragged(event: DragEvent, folder: number | null) {
    if (!event.dataTransfer?.types.includes(DRAG)) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.type === "dragover") {
      over = folder ?? 0;
      return;
    }
    over = null;
    const id = Number(event.dataTransfer.getData(DRAG));
    if (eden.chats.find((chat) => chat.id === id)?.folder !== folder) act("move_chat", { id, folder });
  }
</script>

{#snippet box(label: string)}
  {#if naming}
    <input type="text" bind:value={naming.name} {@attach ready} onkeydown={namingKeys} onblur={() => named(true)} maxlength="100" dir="auto" aria-label={label} placeholder={label} />
  {/if}
{/snippet}

{#snippet more(thing: Thing, label: string)}
  <button class="more" aria-label={label} title="More" aria-haspopup="menu" onclick={(e) => choose(thing, e)}>
    <svg viewBox="0 0 24 24" fill="currentColor"><circle cx="5" cy="12" r="2" /><circle cx="12" cy="12" r="2" /><circle cx="19" cy="12" r="2" /></svg>
  </button>
{/snippet}

{#snippet list(chats: Chat[])}
  <ul>
    {#each chats as chat (chat.id)}
      {#if naming?.kind === "chat" && naming.id === chat.id}
        <li>{@render box(`New name for “${chat.title}”`)}</li>
      {:else}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <li class={["row", { current: chat.id === eden.id && eden.view === "chat", chosen: chat.id === chosen?.chat?.id }]} draggable="true" ondragstart={(e) => e.dataTransfer?.setData(DRAG, String(chat.id))} ondragend={() => (over = null)} oncontextmenu={(e) => choose({ chat }, e)}>
          <button class="title" title={chat.title} dir="auto" onclick={() => open(chat.id)}>{chat.title}</button>
          {@render more({ chat }, `Pin, rename, move or delete “${chat.title}”`)}
        </li>
      {/if}
    {/each}
  </ul>
{/snippet}

<nav aria-label="Chats">
  {#if pinned.length}
    <h2>Pinned</h2>
    {@render list(pinned)}
  {/if}
  {#if eden.chatFolders.length || naming?.kind === "folder"}
    <h2>Chat folders</h2>
    {#if naming?.kind === "folder" && naming.id === undefined}{@render box("Name of the new folder")}{/if}
    {#each eden.chatFolders as folder (folder.id)}
      {const chats = $derived(inside(folder.id))}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class={["folder", { over: over === folder.id }]} ondragover={(e) => dragged(e, folder.id)} ondragleave={() => (over = null)} ondrop={(e) => dragged(e, folder.id)}>
        {#if naming?.kind === "folder" && naming.id === folder.id}
          {@render box(`New name for “${folder.name}”`)}
        {:else}
          <div class={["row", { chosen: folder.id === chosen?.folder?.id }]} oncontextmenu={(e) => choose({ folder }, e)}>
            <button class="title head" aria-expanded={!shut.includes(folder.id)} title={folder.name} onclick={() => toggle(folder.id)}>
              <Icon path={FOLDER} /><span class="name" dir="auto">{folder.name}</span><span class="count" aria-label={`${chats.length} chats`}>{chats.length}</span>
            </button>
            {@render more({ folder }, `Rename or delete the folder “${folder.name}”, or start a chat in it`)}
          </div>
        {/if}
        {#if !shut.includes(folder.id)}
          <div class="inside">
            {#if chats.length}{@render list(chats)}{:else}<p>Empty. Drag a chat here.</p>{/if}
          </div>
        {/if}
      </div>
    {/each}
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class={["rest", { over: over === 0 }]} ondragover={(e) => dragged(e, null)} ondragleave={() => (over = null)} ondrop={(e) => dragged(e, null)}>
    {#each byDate as group (group.name)}
      <h2>{group.name}</h2>
      {@render list(group.chats)}
    {/each}
  </div>
  {#if !eden.chats.length}
    <p>Your chats appear here, typed or spoken. They are saved only on this computer.</p>
  {/if}
</nav>

<Menu bind:this={menu} label="What to do with it" onclosed={() => (chosen = null)}>
  {#if chosen?.chat}
    {const chat = $derived(chosen.chat)}
    {#if moving}
      {#each eden.chatFolders.filter((folder) => folder.id !== chat.folder) as folder (folder.id)}
        <button role="menuitem" onclick={() => act("move_chat", { id: chat.id, folder: folder.id })}><Icon path={FOLDER} /><span>{folder.name}</span></button>
      {/each}
      <button role="menuitem" onclick={() => { menu.close(); newFolder(chat.id); }}><Icon path={NEW_FOLDER} />New chat folder</button>
      {#if chat.folder !== null}
        <button role="menuitem" onclick={() => act("move_chat", { id: chat.id, folder: null })}><Icon path={CROSS} />Take out of the folder</button>
      {/if}
    {:else}
      <button role="menuitem" onclick={() => act("pin_chat", { id: chat.id, pinned: !chat.pinned })}><Icon path={PIN} />{chat.pinned ? "Unpin" : "Pin"}</button>
      <button role="menuitem" onclick={() => rename({ chat })}><Icon path={PEN} />Rename</button>
      <button role="menuitem" onclick={() => { moving = true; menu.again(); }}><Icon path={FOLDER} />Move to a folder</button>
      <button role="menuitem" class={{ sure }} onclick={() => remove("delete_chat", chat.id)}><Icon path={BIN} />{sure ? "Delete for good?" : "Delete"}</button>
    {/if}
  {:else if chosen?.folder}
    {const folder = $derived(chosen.folder)}
    <button role="menuitem" onclick={() => { menu.close(); newChatIn(folder.id); close(); }}><Icon path={PLUS} />New chat in it</button>
    <button role="menuitem" onclick={() => rename({ folder })}><Icon path={PEN} />Rename</button>
    <button role="menuitem" class={{ sure }} onclick={() => remove("delete_chat_folder", folder.id)}><Icon path={BIN} />{sure ? "Delete? Chats stay" : "Delete folder"}</button>
  {/if}
</Menu>

<style>
  nav { flex: 1 1 0; min-height: 110px; overflow-y: auto; margin: 10px 0; }
  h2 { font-size: 16px; font-weight: 400; color: var(--eden-muted); padding: 12px 14px 4px; }
  p { padding: 8px 14px; }
  ul { list-style: none; padding: 0; }
  .row { display: flex; align-items: center; border-radius: 14px; }
  .row:is(:hover, .current, .chosen) { background: var(--eden-surface); }
  .current { font-weight: var(--eden-weight-label); }
  .title { flex: 1; min-width: 0; text-align: start; padding: 8px 8px 8px 14px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .head { display: flex; align-items: center; gap: 10px; }
  .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .count { color: var(--eden-muted); font-variant-numeric: tabular-nums; }
  .inside { margin-left: 23px; border-left: 2px solid var(--eden-surface); padding-left: 3px; }
  .inside p { padding: 4px 11px; color: var(--eden-muted); }
  .folder, .rest { border-radius: 14px; }
  .over { outline: 2px dashed var(--eden-accent); outline-offset: -2px; }
  .more { display: grid; place-items: center; min-height: 36px; padding: 0 12px; opacity: 0; border-radius: 14px; }
  .row:is(:hover, .current, .chosen) .more, .more:focus-visible { opacity: 1; }
  /* Until then, the name has the room. */
  .row:not(:hover, .current, .chosen) .more:not(:focus-visible) { width: 0; padding: 0; overflow: hidden; }
  .more:hover { color: var(--eden-muted); }
  nav :global(svg) { width: 21px; height: 21px; flex: none; }
  input { width: 100%; min-width: 0; padding: 6px 12px; border: 2px solid var(--eden-accent); border-radius: 14px; background: var(--eden-surface); outline: 0; }
  button:focus-visible { outline-offset: -3px; }
</style>
