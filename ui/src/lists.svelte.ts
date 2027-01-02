// The skills, plugins and connectors, as the page "Customize" lists them. They
// are loaded once when the window opens, so that the page is there at once.

import { choose, eden, invoke, on, type Connector, type Plugin, type Skill } from "./eden.svelte";
import { BELL, BOOKS, BULB, CALENDAR, FOLDER, GLOBE, LIST, MEMORY, NOTE, PEN, SKILLS, WORK, YOU, WINDOW } from "./icons";

/** How often something was used, and what did not work lately. Times are in seconds. */
export type Habit = { count: number; last: number; problems: { at: number; what: string; why: string }[] };
export type Tab = "skills" | "plugins" | "connectors";
export const tabs: { tab: Tab; name: string }[] = [
  { tab: "skills", name: "Skills" },
  { tab: "plugins", name: "Plugins" },
  { tab: "connectors", name: "Connectors" },
];

export type Item = {
  /** The name under which its use is counted, such as "skill:quiz". */
  key: string;
  name: string;
  about: string;
  group: string;
  /** Where it comes from, for the details. */
  from: string;
  icon?: string;
  /** It can be switched on and off. A service has to be connected first. */
  switches: boolean;
  on: boolean;
  own: boolean;
  /** Why it does nothing although it is on. */
  waits?: string;
  skill?: Skill;
  plugin?: Plugin;
  service?: Connector;
};

export const lists = $state({
  skills: [] as Skill[],
  plugins: [] as Plugin[],
  services: [] as Connector[],
  google: false,
  node: false,
  habits: {} as Record<string, Habit>,
  ready: false,
  tab: (tabs.find((t) => t.tab === localStorage.getItem("customize"))?.tab ?? "skills") as Tab,
  /** What is open beside each list, by its key. */
  chosen: {} as Partial<Record<Tab, string>>,
});

export async function loadSkills() {
  lists.skills = await invoke<Skill[]>("skills");
}
export async function loadServices() {
  const all = await invoke<{ all: Connector[]; google: boolean; node: boolean }>("connectors");
  [lists.services, lists.google, lists.node] = [all.all, all.google, all.node];
}
export async function loadHabits() {
  lists.habits = await invoke<Record<string, Habit>>("habits");
}
export async function loadLists() {
  await Promise.all([loadSkills(), loadServices(), loadHabits(), invoke<Plugin[]>("plugins").then((all) => (lists.plugins = all))]);
  lists.ready = true;
}

const pluginIcons: Record<string, string> = {
  calendar: CALENDAR,
  reminders: BELL,
  notes: NOTE,
  web: GLOBE,
  browser: WINDOW,
  documents: "M6 3.5h8l4 4v13H6zM14 3.5v4h4M9 12h6M9 16h4",
  memory: MEMORY,
  skills: SKILLS,
  folders: FOLDER,
  focus: "M7 4h10M7 20h10M8 4c0 5 8 6 8 11v5M16 4c0 5-8 6-8 11v5",
  weather: "M7 18a4 4 0 0 1 .4-8A5.5 5.5 0 0 1 18 11.5a3.3 3.3 0 0 1-.5 6.5z",
  money: "M4 8h14l-3-3M20 16H6l3 3",
  apps: "M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM14 14h5v5h-5z",
  sound: "M9 18V6l10-2v12M9 18a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0M19 16a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0",
  screen: "M3 5h18v12H3zM9 21h6M12 17v4",
  control: "M6 4l12 7-5 1.5L10.500 18z",
};
const skillIcons: Record<string, string> = { Writing: PEN, Reading: BOOKS, Learning: BULB, Deciding: LIST, Working: WORK };

export function items(tab: Tab): Item[] {
  if (tab === "skills") {
    return lists.skills.map((skill) => ({
      key: `skill:${skill.id}`, name: skill.name, about: skill.about, group: skill.own ? "Yours" : "From Eden",
      from: skill.own ? "Written by you" : `From Eden, ${skill.group}`, icon: skill.own ? YOU : (skillIcons[skill.group] ?? SKILLS),
      switches: true, on: skill.on, own: skill.own, skill,
    }));
  }
  if (tab === "plugins") {
    return lists.plugins.map((plugin) => ({
      key: `plugin:${plugin.id}`, name: plugin.name, about: plugin.about, group: plugin.group, from: "From Eden",
      icon: pluginIcons[plugin.id] ?? SKILLS, switches: true, on: on(plugin.id), own: false, plugin,
      waits: plugin.id === "focus" && on("focus") && !on("reminders") ? "Waits until Reminders is on" : undefined,
    }));
  }
  const services = lists.services.map((service): Item => ({
    key: `connector:${service.id}`, name: service.name, about: service.about, group: service.connected ? "Connected" : service.group,
    from: service.way === "own" ? "Added by you" : service.connected ? `Connected, ${service.group}` : service.group,
    switches: service.connected, on: service.connected && service.on, own: service.way === "own", service,
  }));
  return [
    ...services.filter((s) => s.service?.connected),
    ...services.filter((s) => !s.service?.connected),
    {
      key: "claude", name: "Let Claude use Eden", about: "Claude can look at your calendar, reminders and notes, and add to them", group: "Eden in Claude",
      from: "The other way round", switches: true, on: !!eden.choices?.claude, own: false,
    },
  ];
}

/** Shows the change at once, and takes it back if it could not be saved. */
export async function turn(item: Item, now: boolean) {
  const { skill, plugin, service } = item;
  if (plugin) {
    const off = (eden.choices?.plugins_off ?? []).filter((id) => id !== plugin.id);
    return choose({ plugins_off: now ? off : [...off, plugin.id] });
  }
  if (!skill && !service) return choose({ claude: now });
  const thing = (skill ? lists.skills.find((s) => s.id === skill.id) : lists.services.find((s) => s.id === service!.id))!;
  thing.on = now;
  try {
    await invoke(skill ? "switch_skill" : "switch_service", { id: thing.id, on: now });
  } catch (why) {
    thing.on = !now;
    throw why;
  }
}

export const filters = [
  { word: "@on", name: "On" },
  { word: "@off", name: "Off" },
  { word: "@yours", name: "Yours" },
  { word: "@problems", name: "With problems" },
];
export const orders = [
  { word: "@sort:name", name: "By name" },
  { word: "@sort:used", name: "Last used first" },
];

/** What fits the words and filters. With words or an order it is one list, and without them it has groups. */
export function find(all: Item[], search: string) {
  const typed = search.toLowerCase().split(/\s+/).filter(Boolean);
  // A filter that is still being typed does nothing yet.
  const words = typed.filter((word) => !word.startsWith("@"));
  const has = (word: string) => typed.includes(word);
  let found = all.filter((item) => {
    if (has("@on") && !(item.switches && item.on)) return false;
    if (has("@off") && !(item.switches && !item.on)) return false;
    if (has("@yours") && !item.own) return false;
    if (has("@problems") && !lists.habits[item.key]?.problems.length) return false;
    const text = `${item.name} ${item.about} ${item.from} ${item.skill?.example ?? item.plugin?.example ?? ""}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
  const order = orders.find(({ word }) => has(word))?.word;
  if (order === "@sort:used") found = found.toSorted((a, b) => (lists.habits[b.key]?.last ?? 0) - (lists.habits[a.key]?.last ?? 0));
  else if (order) found = found.toSorted((a, b) => a.name.localeCompare(b.name));
  else if (words.length) {
    const named = (item: Item) => (item.name.toLowerCase().startsWith(words[0]) ? 0 : item.name.toLowerCase().includes(words[0]) ? 1 : 2);
    found = found.toSorted((a, b) => named(a) - named(b));
  }
  return { found, flat: !!order || words.length > 0 };
}

/** Adds the filter to what is searched for, or takes it out again. Only one of `instead` can be there. */
export function toggle(search: string, word: string, instead: string[] = []) {
  const typed = search.split(/\s+/).filter(Boolean);
  const rest = typed.filter((other) => other !== word && !instead.includes(other));
  return [...rest, ...(typed.includes(word) ? [] : [word]), ""].join(" ").trimStart();
}

/** "Today, 14:05", "Yesterday, 9:30" or "12 March". */
export function when(seconds: number) {
  const [then, now] = [new Date(seconds * 1000), new Date()];
  const day = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const days = Math.round((day(now) - day(then)) / 86400000);
  const time = then.toLocaleTimeString("en-GB", { hour: "numeric", minute: "2-digit" });
  if (days < 2) return `${days === 1 ? "Yesterday" : "Today"}, ${time}`;
  return then.toLocaleDateString("en-GB", { day: "numeric", month: "long", ...(then.getFullYear() !== now.getFullYear() && { year: "numeric" }) });
}
