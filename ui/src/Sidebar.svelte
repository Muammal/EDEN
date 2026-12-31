<script lang="ts">
  import { eden, invoke, loadChats, openChat, type Chat, type Page } from "./eden.svelte";
  import logo from "./identity/logo.svg";

  let { close }: { close: () => void } = $props();
  let sure = $state<number | null>(null);

  const pages: { page: Page; name: string; icon: string }[] = [
    { page: "reminders", name: "Reminders", icon: "M12 7v5l3 2M12 21a8.5 8.5 0 1 0 0-17 8.5 8.5 0 0 0 0 17" },
    { page: "memory", name: "Memory", icon: "M6 4h12v16l-6-4.5L6 20z" },
    { page: "folders", name: "Folders", icon: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" },
    { page: "skills", name: "Skills", icon: "M5 5h6v6H5zM13 5h6v6h-6zM5 13h6v6H5zM16 13v6M13 16h6" },
    { page: "activity", name: "Activity", icon: "M4 6h2M4 12h2M4 18h2M10 6h10M10 12h10M10 18h10" },
    { page: "voice", name: "Voice", icon: "M4 10v4M8 7v10M12 4v16M16 7v10M20 10v4" },
    { page: "keys", name: "API keys", icon: "M12 14a4 4 0 1 1-8 0 4 4 0 0 1 8 0M11 11l8-8M15 7l3 3" },
    { page: "about", name: "Backup and about", icon: "M12 4v10M8 10l4 4 4-4M4 16v4h16v-4" },
  ];

  const groups = $derived.by(() => {
    const midnight = new Date().setHours(0, 0, 0, 0) / 1000;
    const day = 86400;
    const names = ["Today", "Yesterday", "Last 7 days", "Earlier"];
    const found: Chat[][] = [[], [], [], []];
    for (const chat of eden.chats) {
      const age = midnight - chat.updated;
      found[age <= 0 ? 0 : age <= day ? 1 : age <= 7 * day ? 2 : 3].push(chat);
    }
    return names.map((name, i) => ({ name, chats: found[i] })).filter((g) => g.chats.length);
  });

  function open(id: number | null) {
    openChat(id);
    close();
  }

  async function remove(id: number) {
    if (sure !== id) {
      sure = id;
      return;
    }
    sure = null;
    await invoke("delete_chat", { id });
    loadChats();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<aside class="chats night">
  <img src={logo} alt="Eden" width="112" height="36" />
  <button class="new" onclick={() => open(null)}>
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14" /></svg>
    New chat
  </button>
  <nav aria-label="Chats">
    {#each groups as group (group.name)}
      <h2>{group.name}</h2>
      <ul>
        {#each group.chats as chat (chat.id)}
          <li class={{ current: chat.id === eden.id && eden.view === "chat" }} onmouseleave={() => (sure = null)}>
            <button class="title" title={chat.title} onclick={() => open(chat.id)}>{chat.title}</button>
            <button class={["delete", { sure: sure === chat.id }]} aria-label={sure === chat.id ? `Really delete “${chat.title}”` : `Delete “${chat.title}”`} onclick={() => remove(chat.id)} onblur={() => (sure = null)}>
              {#if sure === chat.id}
                Delete?
              {:else}
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12" /></svg>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p>Your chats appear here, typed or spoken. They are saved only on this computer.</p>
    {/each}
  </nav>
  {#each pages as { page, name, icon } (page)}
    <button class={["place", { current: eden.view === page }]} onclick={() => { eden.view = page; close(); }}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d={icon} /></svg>
      {name}
    </button>
  {/each}
</aside>

<style>
  aside {
    width: 272px;
    flex: none;
    display: flex;
    flex-direction: column;
    border-right: 1px solid light-dark(var(--eden-color-night), var(--eden-color-charcoal));
    padding: 22px 12px 14px;
  }
  /* The clear space around the logo is two rays wide. */
  img { display: block; margin: 0 0 22px 12px; }
  .new, .place { display: flex; align-items: center; gap: 12px; min-height: 38px; padding: 0 14px; border-radius: 14px; text-align: left; transition: background var(--eden-fast); }
  .new { font-weight: var(--eden-weight-label); }
  .new, .new:hover, .place:hover, li:hover, li.current, .place.current { background: var(--eden-surface); }
  .place.current, li.current { font-weight: var(--eden-weight-label); }
  svg { width: 21px; height: 21px; flex: none; }
  .new svg, .place.current svg { color: var(--eden-accent); }
  nav { flex: 1; overflow-y: auto; margin: 10px 0; }
  h2 { font-size: 16px; font-weight: 400; color: var(--eden-muted); padding: 12px 14px 4px; }
  ul { list-style: none; padding: 0; }
  li { display: flex; align-items: center; border-radius: 14px; }
  .title { flex: 1; min-width: 0; text-align: left; padding: 8px 0 8px 14px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .delete { display: grid; place-items: center; min-height: 36px; padding: 0 12px; opacity: 0; border-radius: 14px; }
  li:hover .delete, .delete:focus-visible { opacity: 1; }
  .delete:hover, .delete.sure { color: var(--eden-muted); font-weight: var(--eden-weight-label); }
  nav p { padding: 8px 14px; }
  button:focus-visible { outline-offset: -3px; }
</style>
