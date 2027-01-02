<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import ChatModel from "./ChatModel.svelte";
  import { commands, matching, targets, type Command, type Target } from "./commands";
  import { eden, invoke, on, openChat, parts, showBrowser, undo, workIn, working, type Mention, type Mode } from "./eden.svelte";
  import Icon from "./Icon.svelte";
  import { BOOKS, BULB, CHECK, CROSS, FOLDER, GLOBE, LIST, PAPER, PLUS } from "./icons";
  import { lists } from "./lists.svelte";
  import Menu from "./Menu.svelte";
  import { isPicture, MOST, picturesIn, prepare, type Picture } from "./pictures";
  import Suggest from "./Suggest.svelte";

  const allModes: { mode: Mode; name: string; about: string; icon: string }[] = [
    { mode: "browse", name: "Browse", about: "Answer from the web", icon: GLOBE },
    { mode: "research", name: "Deep research", about: "Read several pages and compare them. Takes up to a few minutes and more of your free requests.", icon: BOOKS },
    { mode: "think", name: "Think", about: "Work it out in steps that you can open. Uses more of your free requests.", icon: BULB },
    { mode: "plan", name: "Plan", about: "For bigger jobs: Eden shows you the steps, and begins once you agree.", icon: LIST },
  ];

  const modes = $derived(allModes.filter((m) => ["think", "plan"].includes(m.mode) || on("web")));

  let text = $state("");
  let box = $state<HTMLTextAreaElement>();
  let chooser = $state<HTMLInputElement>();
  let mode = $state<Mode>("auto");
  let pictures = $state<Picture[]>([]);
  /** The names of the files for the next message, and how many are being read. */
  let files = $state<string[]>([]);
  let reading = $state(0);
  let problem = $state("");
  let over = $state(false);
  let menu: Menu;
  /** The names of the folders on this computer that Eden may work in. */
  let places = $state<string[]>([]);
  /** Things to do with text that is selected in another app. */
  const ideas = ["Make it friendlier", "Correct mistakes", "Make it shorter", "Translate it into English", "Explain it"];
  const busy = $derived(working());
  const listening = $derived(eden.look === "listening");
  // One button: it sends what is written, stops Eden, or lets you talk.
  const act = $derived(text.trim() || pictures.length || files.length ? "Send" : busy || listening ? "Stop" : eden.look === "muted" ? "The microphone is muted" : "Talk to Eden");

  const id = $props.id();
  let model: ChatModel;
  onMount(() => {
    // The keys belong to an open question first.
    if (!eden.ask) box?.focus();
  });
  // Something to try, from another page. It waits for the new chat.
  $effect(() => {
    if (!eden.begin || eden.messages.length || eden.answer !== null) return;
    [text, eden.begin] = [eden.begin, ""];
    tick().then(() => box?.focus());
  });

  /** What is pointed at with "@", by what is written for it. */
  let mentions = $state<(Mention & { label: string })[]>([]);

  // The list for "/" and "@".
  let list = $state<{ kind: "command"; items: Command[] } | { kind: "target"; items: Target[]; from: number } | null>(null);
  let at = $state(0);
  let asked = 0;

  /** Looks at what is written in front of the cursor. */
  async function suggest() {
    const before = text.slice(0, box?.selectionStart ?? text.length);
    const now = ++asked;
    const command = before.match(/^\/(\S*)$/);
    if (command) {
      const items = matching(commands(lists.skills), command[1]);
      [list, at] = [items.length ? { kind: "command", items } : null, 0];
      return;
    }
    const pointed = before.match(/(?:^|\s)@(\S{0,60})$/);
    if (!pointed) return void (list = null);
    const items = await targets(pointed[1]);
    // The user may have gone on writing in the meantime.
    if (now === asked) [list, at] = [items.length ? { kind: "target", items, from: before.length - pointed[1].length } : null, 0];
  }

  const shown = $derived(
    list?.kind === "command" ? list.items.map((c) => ({ icon: c.icon, title: `/${c.name}`, about: c.about }))
      : list?.kind === "target" ? list.items.map((t) => ({ icon: t.icon, title: t.label, about: t.about })) : [],
  );

  async function pick(i: number) {
    if (list?.kind === "command") {
      const command = list.items[i];
      list = null;
      if (run(command, "") && command.rest) return;
      text = command.begin ? `/${command.name} ` : "";
    } else if (list?.kind === "target") {
      const { label, kind, name } = list.items[i];
      const end = box?.selectionStart ?? text.length;
      const cursor = list.from + label.length + 1;
      text = `${text.slice(0, list.from)}${label} ${text.slice(end).trimStart()}`;
      mentions = [...mentions.filter((m) => m.label !== label), { label, kind, name }];
      list = null;
      await tick();
      box?.setSelectionRange(cursor, cursor);
    }
    await tick();
    box?.focus();
  }

  /** Does what a command stands for. Returns whether the message goes on with `rest`. */
  function run(command: Command, rest: string) {
    if (command.mode) mode = command.mode;
    if (command.skill) eden.skill = command.skill;
    if (command.begin && rest) rest = command.begin + rest;
    if (command.act || command.mode || command.skill || rest) text = rest;
    if (command.act === "files") chooser?.click();
    if (command.act === "browser") showBrowser();
    if (command.act === "model") model.show();
    if (command.act === "clear") openChat(null);
    if (command.act === "undo") undoLast();
    return !command.act && !command.begin;
  }

  async function undoLast() {
    const act = [...eden.messages.flatMap((m) => m.acts), ...eden.acts].findLast((a) => a.change !== null && a.state === "done" && !a.undone);
    try {
      if (!act) throw "in this chat, Eden has changed no file that could be undone";
      await undo(act);
      problem = "";
    } catch (why) {
      problem = `Nothing was undone: ${why}.`;
    }
  }

  /** The user's earlier messages, and which of them is in the box. */
  const earlier = $derived(eden.messages.filter((m) => m.mine).map((m) => parts(m.text).text));
  let recalled = $state<number | null>(null);

  function recall(step: -1 | 1) {
    const next = (recalled ?? earlier.length) + step;
    if (next < 0 || (recalled === null && step === 1)) return false;
    [recalled, text] = next >= earlier.length ? [null, ""] : [next, earlier[next]];
    return true;
  }

  // An earlier message comes back into the box, and what was there waits.
  let held = "";
  let undoes = $state(false);
  let editing = false;
  $effect(() => {
    const edit = eden.edit;
    untrack(() => {
      if (edit) {
        if (!editing) held = text;
        [editing, undoes, text] = [true, false, edit.text];
        pictures = edit.pictures.map((small) => ({ full: small, small }));
        tick().then(() => box?.focus());
      } else if (editing) {
        [editing, text, pictures] = [false, held, []];
      }
    });
  });

  async function choosePlace(event: MouseEvent) {
    const by = event.currentTarget as HTMLElement;
    const { left, top } = by.getBoundingClientRect();
    places = (await invoke<[string, string][]>("folders")).map(([name]) => name);
    menu.open(left, top - 6, by, true);
  }

  async function setPlace(name: string | null) {
    menu.close();
    await workIn(name);
    box?.focus();
  }

  async function addPlace() {
    menu.close();
    problem = "";
    try {
      const name = await invoke<string | null>("add_folder");
      if (name) await setPlace(name);
    } catch (why) {
      problem = `This folder was not added: ${why}.`;
    }
  }

  async function send(idea?: string) {
    if (idea) text = idea;
    const command = text.match(/^\/(\S+)\s*([^]*)$/);
    const known = command && commands(lists.skills).find((c) => c.name === command[1].toLowerCase());
    if (known && !run(known, command[2]) && (known.act || !command[2])) return;
    if ((!text.trim() && !pictures.length && !files.length) || reading) return;
    const edit = eden.edit;
    const request = {
      text, aloud: eden.aloud, mode, skill: eden.skill?.id ?? null, pictures: $state.snapshot(pictures), files: $state.snapshot(files),
      mentions: mentions.filter((m) => text.includes(`@${m.label}`)).map(({ kind, name }) => ({ kind, name })),
      from: edit?.from ?? null, undo: undoes, kept: edit?.files ?? [],
    };
    const [skill, points] = [eden.skill, mentions];
    // Every choice is for one message, because the free requests are few.
    [text, mode, pictures, files, problem, eden.skill, mentions, recalled] = ["", "auto", [], [], "", null, [], null];
    [editing, eden.edit] = [false, null];
    try {
      await invoke("send", { request });
    } catch (why) {
      eden.edit = edit;
      await tick();
      [text, mode, pictures, files, eden.skill, mentions] = [request.text, request.mode, request.pictures, request.files, skill, points];
      [undoes, problem] = [request.undo, `Not sent: ${why}.`];
    }
  }

  /** Eden keeps a copy of each file, and says at once if it cannot be read. */
  async function read(file: File) {
    if (files.length >= 5) return "Eden can take 5 files at a time.";
    if (file.size > 40 * 2 ** 20) return `“${file.name}” is larger than 40 MB.`;
    reading++;
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      files.push(await invoke<string>("attach", bytes, { headers: { name: encodeURIComponent(file.name) } }));
    } catch (why) {
      return `“${file.name}” was not added: ${why}.`;
    } finally {
      reading--;
    }
    return "";
  }

  function leaveOut(name: string) {
    files = files.filter((other) => other !== name);
    invoke("unattach", { name });
  }

  async function attach(all: File[]) {
    problem = "";
    for (const file of all) {
      if (!isPicture(file)) {
        problem ||= await read(file);
        continue;
      }
      if (pictures.length >= MOST) {
        problem = `Eden can look at ${MOST} pictures at a time.`;
        return;
      }
      try {
        pictures.push(await prepare(file));
      } catch {
        problem = "This picture has a format that Eden cannot read.";
      }
    }
    box?.focus();
  }

  function onpaste(event: ClipboardEvent) {
    const files = picturesIn(event.clipboardData);
    // Text that was copied together with a picture of it stays text.
    if (!files.length || event.clipboardData?.getData("text/plain")) return;
    event.preventDefault();
    attach(files);
  }

  function ondrop(event: DragEvent) {
    if (!event.dataTransfer?.types.includes("Files")) return;
    event.preventDefault();
    over = false;
    attach([...event.dataTransfer.files]);
  }

  function ondragover(event: DragEvent) {
    if (!event.dataTransfer?.types.includes("Files")) return;
    event.preventDefault();
    over = true;
  }

  function onkeydown(event: KeyboardEvent) {
    if (list && !event.isComposing) {
      const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
      const chosen = (event.key === "Enter" && !event.shiftKey) || event.key === "Tab";
      if (step || chosen || event.key === "Escape") {
        event.preventDefault();
        if (step) at = (at + step + shown.length) % shown.length;
        else if (chosen) pick(at);
        else list = null;
        return;
      }
    }
    const old = recalled !== null && text === earlier[recalled];
    if ((event.key === "ArrowUp" && (!text || old)) || (event.key === "ArrowDown" && old)) {
      if (recall(event.key === "ArrowUp" ? -1 : 1)) event.preventDefault();
      return;
    }
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      send();
    }
  }

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    if (text.trim() || pictures.length || files.length) send();
    else invoke(act === "Stop" ? "stop" : "talk");
  }

  function toggleAloud() {
    eden.aloud = !eden.aloud;
    localStorage.setItem("aloud", eden.aloud ? "yes" : "no");
  }
</script>

<svelte:window {ondragover} {ondrop} ondragleave={(e) => !e.relatedTarget && (over = false)} />

{#if problem}<p class="error" role="alert">{problem}</p>{/if}
<form class={["composer", { over }]} {onsubmit} {onpaste}>
  {#if list}<Suggest id="{id}-list" label={list.kind === "command" ? "Commands" : "Files, notes and days"} items={shown} bind:at {pick} />{/if}
  {#if eden.edit}
    <div class="edit">
      <p>
        <strong>Changing an earlier message</strong>
        <button type="button" aria-label="Leave the message as it is" title="Leave it as it is" onclick={() => (eden.edit = null)}><Icon path={CROSS} /></button>
      </p>
      {#if eden.edit.after}<p>When you send it, {eden.edit.after === 1 ? "the message" : `the ${eden.edit.after} messages`} after it will be deleted.</p>{/if}
      {#if eden.edit.files.length}<p>Still attached: {eden.edit.files.join(", ")}</p>{/if}
      {#if eden.edit.changes}
        <label><input type="checkbox" bind:checked={undoes} />Also undo {eden.edit.changes === 1 ? "the change" : `the ${eden.edit.changes} changes`} that Eden made to files since then</label>
      {/if}
    </div>
  {/if}
  {#if pictures.length || files.length || reading || eden.skill}
    <div class="with">
      {#if eden.skill}
        <span class="skill">Skill: {eden.skill.name}
          <button type="button" aria-label={`Do not use the skill “${eden.skill.name}”`} onclick={() => (eden.skill = null)}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="m7 7 10 10M17 7 7 17" /></svg></button>
        </span>
      {/if}
      {#each files as name (name)}
        <span class="skill"><Icon path={PAPER} /><span class="name" dir="auto">{name}</span>
          <button type="button" aria-label={`Do not send “${name}”`} onclick={() => leaveOut(name)}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="m7 7 10 10M17 7 7 17" /></svg></button>
        </span>
      {/each}
      {#if reading}<span class="skill reading" role="status">Reading the file…</span>{/if}
      {#each pictures as picture, i (picture.small)}
        <span class="picture">
          <img src={picture.small} alt="Picture {i + 1} to send" />
          <button type="button" aria-label="Remove picture {i + 1}" onclick={() => pictures.splice(i, 1)}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="m7 7 10 10M17 7 7 17" /></svg></button>
        </span>
      {/each}
    </div>
  {/if}
  {#if eden.selected}
    <div class="selected">
      <p><strong>Selected in {eden.selected.app}</strong><button type="button" aria-label="Do not use the selected text" title="Do not use it" onclick={() => invoke("drop_selected")}><Icon path={CROSS} /></button></p>
      <blockquote dir="auto">{eden.selected.text}</blockquote>
      <div class="ideas">
        {#each ideas as idea (idea)}<button type="button" onclick={() => send(idea)}>{idea}</button>{/each}
      </div>
    </div>
  {/if}
  <div class="line">
  <textarea bind:this={box} bind:value={text} {onkeydown} oninput={suggest} onclick={suggest} onblur={() => (list = null)} rows="1" dir="auto" role="combobox" aria-autocomplete="list" aria-expanded={!!list} aria-controls="{id}-list" aria-activedescendant={list ? `${id}-list-${at}` : undefined} aria-label="Message to Eden" placeholder={over ? "Drop it here" : listening ? "Listening" : eden.selected ? "What should I do with it?" : eden.skill?.example ? `For example: ${eden.skill.example}` : busy ? eden.browser ? "Add a message" : "Add a message for when Eden is done" : eden.browser ? "Ask anything" : "Ask anything. / for commands, @ for files"}></textarea>
  <ChatModel bind:this={model} bind:problem />
  <button type="button" class={["icon", "aloud", { on: eden.aloud }]} aria-pressed={eden.aloud} aria-label="Read answers aloud" title={eden.aloud ? "Typed messages are answered aloud" : "Typed messages are answered in writing only"} onclick={toggleAloud}>
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 10v4h3l5 4V6L7 10z" fill="currentColor" />{#if eden.aloud}<path d="M16 9.5a4 4 0 0 1 0 5M18.5 7a8 8 0 0 1 0 10" />{:else}<path d="m16.5 9.5 5 5M21.5 9.5l-5 5" />{/if}</svg>
  </button>
  <button class="act" disabled={act === "The microphone is muted"} aria-label={act} title={act}>
    {#if act === "Send"}
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M12 19V5M6 11l6-6 6 6" /></svg>
    {:else if act === "Stop"}
      <svg viewBox="0 0 24 24" fill="currentColor"><rect x="6.5" y="6.5" width="11" height="11" rx="3" /></svg>
    {:else}
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round"><path d="M6 9.5v5M12 6v12M18 9.5v5" /></svg>
    {/if}
  </button>
  </div>
  <div class="modes" role="group" aria-label="How to answer the next message">
    <button type="button" title="Add pictures, PDF, Word, Excel, PowerPoint or text files. You can also drop them here." onclick={() => chooser?.click()}>
      <Icon path={PAPER} /><span>Add files</span>
    </button>
    {#if on("folders")}<button type="button" class={["place", { chosen: eden.place }]} aria-haspopup="menu" title={eden.place ? `This chat works in “${eden.place}”` : "Let this chat work in a folder on this computer"} onclick={choosePlace}>
      <Icon path={FOLDER} /><span dir="auto">{eden.place ?? "Folder"}</span>
    </button>{/if}
    {#each modes as m (m.mode)}
      <button type="button" class={{ chosen: mode === m.mode }} aria-pressed={mode === m.mode} title={m.about} onclick={() => { mode = mode === m.mode ? "auto" : m.mode; box?.focus(); }}>
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d={m.icon} /></svg><span>{m.name}</span>
      </button>
    {/each}
  </div>
  <input bind:this={chooser} type="file" accept="image/*,.pdf,.docx,.xlsx,.xlsm,.pptx,.odt,.txt,.md,.csv,.tsv,.rtf,.html,.json,.xml,.srt,.vtt,.tex,.py,.js,.ts,.java,.c,.cpp,.cs,.sql,.log" multiple hidden onchange={() => { attach([...(chooser?.files ?? [])]); if (chooser) chooser.value = ""; }} />
</form>

<Menu bind:this={menu} label="The folder this chat works in">
  {#each places as name (name)}
    <button role="menuitemradio" aria-checked={name === eden.place} onclick={() => setPlace(name)}><Icon path={FOLDER} /><span>{name}</span>{#if name === eden.place}<Icon path={CHECK} />{/if}</button>
  {/each}
  <button role="menuitem" onclick={addPlace}><Icon path={PLUS} />Choose another folder</button>
  {#if eden.place}<button role="menuitem" onclick={() => setPlace(null)}><Icon path={CROSS} />No folder</button>{/if}
  <p>Eden can read, search and change the files there. It asks you before every change. What it reads goes to your language model.</p>
</Menu>

<style>
  .composer {
    position: relative;
    width: 100%;
    padding: 8px;
    border-radius: 32px;
    background: var(--panel);
    color: var(--eden-color-light);
  }
  .composer:focus-within { outline: 2px solid light-dark(transparent, var(--eden-color-honey)); }
  textarea {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    resize: none;
    background: none;
    padding: 10px 0;
    font-size: 18px;
    line-height: 1.5;
    field-sizing: content;
    min-height: 47px;
    max-height: 34vh;
    scrollbar-color: var(--eden-color-honey) transparent;
  }
  textarea::placeholder { color: var(--eden-color-sand); opacity: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .over { outline: 3px dashed var(--eden-color-gold); outline-offset: 3px; }
  .line { display: flex; align-items: flex-end; gap: 6px; padding-left: 16px; }
  .with, .modes { display: flex; flex-wrap: wrap; gap: 6px 2px; padding: 4px 8px; }
  .with { align-items: center; gap: 10px; padding: 8px 12px; }
  .modes > button {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 40px;
    padding: 0 11px;
    border-radius: var(--eden-radius-pill);
    transition: background var(--eden-fast);
  }
  .modes > button:hover { background: var(--on-panel); }
  .modes .chosen, .modes .chosen:hover { background: var(--eden-color-gold); color: var(--eden-color-night); font-weight: var(--eden-weight-label); }
  .modes > button :global(svg) { width: 21px; height: 21px; flex: none; }
  .place span { max-width: 180px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .skill { display: flex; align-items: center; gap: 6px; padding-left: 14px; border-radius: var(--eden-radius-pill); background: var(--on-panel); color: var(--eden-color-sun); }
  .skill :global(> svg) { margin-left: -4px; }
  .name { max-width: 240px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .reading { padding: 5px 14px; }
  .skill button, .picture button { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 50%; }
  .skill :global(svg), .picture svg { width: 18px; height: 18px; }
  .edit { display: grid; gap: 4px; padding: 6px 12px 8px 16px; }
  .edit p { display: flex; align-items: center; justify-content: space-between; }
  .edit strong { color: var(--eden-color-sun); }
  .edit button { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 50%; }
  .edit :global(svg) { width: 20px; height: 20px; }
  .edit label { display: flex; align-items: center; gap: 10px; min-height: 32px; cursor: pointer; }
  .edit input { min-height: 0; width: 20px; height: 20px; accent-color: var(--eden-color-gold); }
  .selected { padding: 8px 12px 10px 16px; }
  .selected p { display: flex; align-items: center; justify-content: space-between; color: var(--eden-color-sun); }
  .selected p button { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 50%; }
  .selected :global(svg) { width: 20px; height: 20px; }
  blockquote { margin: 0; padding-inline-start: 12px; border-inline-start: 4px solid var(--eden-color-gold); max-height: 5.6em; overflow-y: auto; white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.4; }
  .ideas { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 12px; }
  .ideas button { min-height: 38px; padding: 0 16px; border-radius: var(--eden-radius-pill); background: var(--on-panel); }
  .ideas button:hover { background: var(--eden-color-gold); color: var(--eden-color-night); }
  .picture { position: relative; }
  .picture img { display: block; height: 76px; max-width: 160px; object-fit: cover; border-radius: 14px; }
  .picture button { position: absolute; top: -8px; right: -8px; width: 28px; height: 28px; background: var(--eden-color-gold); color: var(--eden-color-night); }
  .error { margin: 0 0 10px; }
  @media (max-width: 560px) { .modes > button:not(.chosen) span { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); } .modes > button { padding: 0 12px; } }
  .icon { width: 48px; height: 48px; }
  .icon:hover:not(:disabled) { background: var(--on-panel); }
  .on { color: var(--eden-color-sun); }
  .act {
    flex: none;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: var(--eden-color-gold);
    color: var(--eden-color-night);
    transition: background var(--eden-fast);
  }
  .act:hover:not(:disabled) { background: var(--eden-color-sun); }
  .act:disabled { opacity: 0.45; }
  .act svg { width: 26px; height: 26px; }
  button:focus-visible { outline-color: var(--eden-color-light); outline-offset: 0; }
</style>
