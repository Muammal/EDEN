<script lang="ts">
  import { eden, invoke, loadChats, openChat, type Chat, type Page } from "./eden.svelte";
  import Orb from "./Orb.svelte";

  let { close }: { close: () => void } = $props();
  let sure = $state<number | null>(null);

  const pages: { page: Page; name: string; icon: string }[] = [
    { page: "reminders", name: "Reminders", icon: "M12 7v5l3 2M12 21a8.5 8.5 0 1 0 0-17 8.5 8.5 0 0 0 0 17" },
    { page: "memory", name: "Memory", icon: "M6 4h12v16l-6-4.5L6 20z" },
    { page: "activity", name: "Activity", icon: "M4 6h2M4 12h2M4 18h2M10 6h10M10 12h10M10 18h10" },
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

<aside class="chats">
  <div class="name"><Orb look={eden.look} size={18} /> Eden</div>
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
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12" /></svg>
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
    <button class={["page", { current: eden.view === page }]} onclick={() => { eden.view = page; close(); }}>
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d={icon} /></svg>
      {name}
    </button>
  {/each}
</aside>

<style>
  aside {
    width: 252px;
    flex: none;
    display: flex;
    flex-direction: column;
    background: var(--side);
    border-right: 1px solid var(--line);
    padding: 16px 10px 10px;
  }
  .name { display: flex; align-items: center; gap: 10px; font: 500 20px/1 var(--serif); padding: 2px 10px 18px; }
  .new, .page { display: flex; align-items: center; gap: 10px; padding: 8px 10px; border-radius: 9px; text-align: left; }
  .new { color: var(--gold-text); font-weight: 600; }
  .new:hover, .page:hover, li:hover { background: var(--hover); }
  svg { width: 18px; height: 18px; flex: none; }
  nav { flex: 1; overflow-y: auto; margin: 10px 0; }
  h2 { font-size: 12.5px; font-weight: 400; color: var(--soft); padding: 12px 10px 4px; }
  ul { list-style: none; padding: 0; }
  li { display: flex; align-items: center; border-radius: 9px; }
  li.current, .page.current { background: var(--mine); }
  .title { flex: 1; min-width: 0; text-align: left; padding: 7px 10px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .delete { display: grid; place-items: center; padding: 6px 8px; color: var(--soft); opacity: 0; font-size: 12.5px; border-radius: 9px; }
  li:hover .delete, .delete:focus-visible { opacity: 1; }
  .delete:hover, .delete.sure { color: var(--bad); }
  nav p { color: var(--soft); padding: 8px 10px; font-size: 13.5px; }
</style>
