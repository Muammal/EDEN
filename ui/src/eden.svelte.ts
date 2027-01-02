// Everything the window knows, kept up to date by Eden.

import type { SunState } from "./identity/sun";
import { draw, follow, keep, read, type Looks } from "./looks";

type Core = {
  invoke<T>(command: string, args?: Record<string, unknown> | Uint8Array, options?: { headers: Record<string, string> }): Promise<T>;
  Channel: new <T>() => { onmessage: (message: T) => void };
};
const core: Core = (window as any).__TAURI__.core;
export const invoke = core.invoke;

export type Source = { title: string; url: string; text: string; date?: string };
/** One line of the log: something that Eden does on the way to an answer. */
export type Act = {
  kind: string;
  title: string;
  about: string;
  /** What the line opens to. With `diff`, its lines begin with "+ ", "- " or two spaces. */
  detail: string;
  diff: boolean;
  state: "running" | "done" | "failed" | "refused" | "stopped";
  ms: number;
  /** After this many letters of the answer. */
  at: number;
  steps: string[];
  done: number;
  /** The change to a file that can be undone. */
  change: number | null;
  undone: boolean;
  /** The name of the document that was made. */
  file?: string;
};
/** `pictures` are small copies, as addresses that contain the picture. */
export type Message = { mine: boolean; text: string; sources: Source[]; pictures: string[]; acts: Act[] };
/** What a search has found, for the island. `pictures` is true when they are the answer. */
export type Found = { about: string; pictures: boolean; cards: { title: string; url: string; date?: string; picture: string | null }[] };
/** `adds` and `brings` are tokens: in every request while it is on, and in one that uses it. */
export type Skill = { id: string; name: string; group: string; about: string; example: string; on: boolean; own: boolean; adds: number; brings: number };
/** How Eden goes about the next answer. */
export type Mode = "auto" | "browse" | "research" | "think" | "plan";
/** What the browser beside the chat shows. With `full`, Eden may use it without asking first. */
export type Browsing = { url: string; title: string; loading: boolean; back: boolean; forward: boolean; full: boolean; working: boolean };
/** Something that the text of a message points at with "@". */
export type Mention = { kind: "file" | "note" | "day"; name: string };
/** A message that waits. With `soon`, Eden reads it after the step it is doing now. */
export type Waiting = { id: number; text: string; soon: boolean };
/** An earlier message that is being written again. `from` counts the user's messages. */
export type Edit = { from: number; text: string; files: string[]; pictures: string[]; after: number; changes: number };
export type Chat = { id: number; title: string; updated: number; pinned: boolean; folder: number | null };
export type ChatFolder = { id: number; name: string };
/** What the user can change on the page "Settings". */
export type Choices = {
  name: string;
  home: string;
  about_me: string;
  answers: "short" | "normal" | "long";
  text_size: number;
  island: boolean;
  sounds: boolean;
  speak_reminders: boolean;
  /** Eden reminds this long before an appointment. Below 0 it does not. */
  event_minutes: number;
  /** Claude may use the calendar, reminders and notes. */
  claude: boolean;
  /** Plugins that are switched off, by their ids. */
  plugins_off: string[];
  keep_listening: boolean;
  /** Eden stops listening after this many seconds without a word. */
  quiet_seconds: number;
  /** "07:30", or empty for no briefing. */
  briefing: string;
  check_updates: boolean;
};
/** A part of Eden that can be switched off. `page` is the one that belongs to it. */
export type Plugin = {
  id: string; name: string; group: string; about: string; example: string; page: string;
  tools: { name: string; asks: "looks" | "writes" | "sometimes" | "always" }[];
  /** About how many tokens it adds to every request while it is on. */
  adds: number;
};
/** A service that Eden can be connected to. Each tool has its name, and whether it only reads. */
export type Connector = { id: string; name: string; group: string; about: string; way: "open" | "sign_in" | "google" | "token" | "program" | "own"; connected: boolean; on: boolean; tools: [string, boolean][] };
/** Text that is selected in another app. */
export type Selected = { app: string; text: string };
/** A chat in which something was found, and the message it is in. */
export type Hit = { chat: number; title: string; text: string; message: number | null };
/** A service that a key opens. */
export type Service = { id: string; name: string; about: string; free: boolean; search: boolean; saved: boolean; model: string };
export type Look = "waiting" | "listening" | "thinking" | "asking" | "speaking" | "muted" | "problem";
type Step = { tool: "search" | "pictures" | "read" | "weather" | "open" | "find" | "sound" | "screen" | "look" | "think" | "file" | "wait" | "calendar" | "offline" | "money" | "service"; about: string };
export type Question = { title: string; detail: string; note: string; yes: string; diff: boolean; steps: string[]; click: boolean; always: string };
export type Deed = { at: number; what: string; outcome: string };

const pages = ["chat", "keys", "local", "activity", "memory", "reminders", "voice", "folders", "skills", "about", "welcome", "settings", "calendar", "notes", "plugins", "connectors"] as const;
export type Page = (typeof pages)[number];

type Show =
  | { kind: "opened"; id: number | null; messages: Message[]; answer: string | null; sources: Source[]; acts: Act[]; since: number | null; place: string | null }
  | { kind: "place"; place: string | null }
  | { kind: "browser"; now: Browsing }
  | { kind: "selected"; selected: Selected | null }
  | { kind: "draft"; app: string }
  | { kind: "request"; id: number; text: string; pictures: string[] }
  | { kind: "act"; number: number; act: Act }
  | { kind: "queue"; waiting: Waiting[] }
  | { kind: "delta"; text: string }
  | { kind: "step"; step: Step }
  | { kind: "sources"; sources: Source[] }
  | { kind: "found"; found: Found | null; fresh: boolean }
  | { kind: "ask"; id: number; question: Question; number: number | null }
  | { kind: "settled" }
  | { kind: "done" }
  | { kind: "notice"; text: string; needs_key: boolean }
  | { kind: "instead"; text: string }
  | { kind: "status"; look: Look; text: string }
  | { kind: "noted" }
  | { kind: "choices"; choices: Choices }
  | { kind: "page"; page: Page };

export const eden = $state({
  id: null as number | null,
  messages: [] as Message[],
  /** The answer that is being written, or null. */
  answer: null as string | null,
  sources: [] as Source[],
  found: null as Found | null,
  /** Whether the island is open to show that. */
  open: false,
  /** The pictures that belong to the answer that is being written. */
  pictures: [] as string[],
  /** What Eden has done for the answer that is being written. */
  acts: [] as Act[],
  /** When that began. */
  since: 0,
  /** The messages that wait until Eden is free. */
  waiting: [] as Waiting[],
  edit: null as Edit | null,
  step: "",
  /** What Eden may only do once the user allows it. With a number, "allow" and the number may be said instead of clicking. */
  ask: null as { id: number; question: Question; number: number | null } | null,
  notice: null as { text: string; needsKey: boolean } | null,
  /** Why another model than the chosen one has answered. */
  instead: "",
  look: "waiting" as Look,
  status: "",
  /** How loud the microphone is while Eden listens, from 0 to 1. */
  level: 0,
  chats: [] as Chat[],
  chatFolders: [] as ChatFolder[],
  /** The chat folder for a chat that has no message yet. */
  folder: null as number | null,
  /** The folder on this computer that the open chat is about. */
  place: null as string | null,
  /** What the next message is about. */
  selected: null as Selected | null,
  /** The app in which an answer can replace what is selected there. */
  draft: null as string | null,
  /** The message that a search has found, by its place in the chat. */
  jump: null as number | null,
  choices: null as Choices | null,
  looks: read(),
  view: pages.find((page) => location.hash === `#${page}`) ?? ((localStorage.getItem("welcomed") ? "chat" : "welcome") as Page),
  /** Counts up when memories or reminders have changed. */
  noted: 0,
  browsing: { url: "", title: "", loading: false, back: false, forward: false, full: false, working: false } as Browsing,
  /** Whether there is room for the browser beside the chat. */
  browser: false,
  /** Sources in the side panel, or null when it is closed. */
  panel: null as Source[] | null,
  /** Is there any language model, through a key or on this computer? */
  canAnswer: true,
  /** Counts up when a key or a model on this computer has changed. */
  models: 0,
  /** The skill for the next message. */
  skill: null as Skill | null,
  /** What the box of the next new chat begins with. */
  begin: "",
  aloud: localStorage.getItem("aloud") === "yes",
});

export async function loadChats() {
  [eden.chats, eden.chatFolders] = await Promise.all([invoke<Chat[]>("chats"), invoke<ChatFolder[]>("chat_folders")]);
}

/** The title bar belongs to Windows, so Eden has to paint it. */
function redraw() {
  invoke("paint", draw(eden.looks)).catch(() => {});
}

export function setLooks(change: Partial<Looks>) {
  Object.assign(eden.looks, change);
  keep(eden.looks);
  redraw();
}
// Also before the first page is drawn, so that it does not flash.
redraw();
follow(redraw);

export async function loadKeys() {
  const all = await invoke<Service[]>("services");
  eden.models++;
  eden.canAnswer = await invoke<boolean>("can_answer");
  return all;
}

/** What the sun does. While the microphone is off, its rays are out. */
export function sunState(): SunState {
  if (eden.ask || eden.look === "asking" || eden.look === "problem") return "waiting";
  if (eden.look === "listening") return "listening";
  if (eden.look === "speaking" || (eden.answer && !eden.step)) return "answering";
  if (eden.look === "thinking" || eden.answer !== null) return "thinking";
  return eden.look === "muted" ? "working" : "idle";
}

// The sun and its wave follow the voice.
setInterval(async () => {
  if (eden.look === "listening") eden.level = (await invoke<{ level: number }>("hearing")).level;
}, 100);

function describe(step: Step) {
  if (step.tool === "search") return `Searching the web for “${step.about}”`;
  if (step.tool === "pictures") return `Looking for pictures of “${step.about}”`;
  if (step.tool === "read") return `Reading ${site(step.about)}`;
  if (step.tool === "weather") return `Checking the weather in ${step.about}`;
  if (step.tool === "open") return `Opening ${step.about.includes("://") ? site(step.about) : step.about}`;
  if (step.tool === "find") return `Looking for files named “${step.about}”`;
  if (step.tool === "look") return `Looking at ${step.about}`;
  if (step.tool === "think") return `Thinking: ${step.about}`;
  if (step.tool === "wait") return "Waiting a few seconds for the free limit";
  return step.about;
}

export function site(url: string) {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

function receive(show: Show) {
  switch (show.kind) {
    case "opened":
      eden.id = show.id;
      [eden.folder, newIn] = [newIn, null];
      eden.place = show.place;
      [eden.jump, jumpTo] = [jumpTo, null];
      eden.draft = null;
      eden.instead = "";
      eden.messages = show.messages;
      eden.answer = show.answer;
      eden.sources = show.sources;
      eden.acts = show.acts;
      eden.since = Date.now() - (show.since ?? 0);
      eden.edit = null;
      eden.step = "";
      eden.found = null;
      eden.open = false;
      eden.pictures = [];
      eden.notice = null;
      eden.panel = null;
      loadChats();
      break;
    case "place":
      eden.place = show.place;
      break;
    case "browser":
      // Eden has opened a page.
      if (show.now.url && !eden.browsing.url) showBrowser();
      eden.browsing = show.now;
      break;
    case "selected":
      eden.selected = show.selected;
      if (show.selected) eden.view = "chat";
      break;
    case "draft":
      eden.draft = show.app;
      break;
    case "request":
      eden.id = show.id;
      eden.jump = null;
      eden.instead = "";
      eden.messages.push({ mine: true, text: show.text, sources: [], pictures: show.pictures, acts: [] });
      eden.answer = "";
      eden.sources = [];
      eden.acts = [];
      eden.since = Date.now();
      eden.step = "";
      eden.notice = null;
      loadChats();
      break;
    case "delta":
      eden.answer = (eden.answer ?? "") + show.text;
      eden.step = "";
      break;
    case "step":
      eden.step = describe(show.step);
      break;
    case "act":
      eden.acts[show.number] = show.act;
      break;
    case "queue":
      eden.waiting = show.waiting;
      break;
    case "sources":
      eden.sources = show.sources;
      break;
    case "found":
      // What was there stays in the island while it closes.
      if (show.found) eden.found = show.found;
      if (show.fresh) eden.open = show.found !== null;
      eden.pictures = show.found?.pictures ? show.found.cards.flatMap((card) => card.picture ?? []) : [];
      break;
    case "ask":
      eden.ask = { id: show.id, question: show.question, number: show.number };
      eden.view = "chat";
      break;
    case "settled":
      eden.ask = null;
      break;
    case "done":
      if (eden.answer?.trim() || eden.acts.length) {
        const acts = eden.acts.map((act) => (act.state === "running" ? { ...act, state: "stopped" as const } : act));
        eden.messages.push({ mine: false, text: eden.answer ?? "", sources: eden.sources, pictures: eden.pictures, acts });
      }
      eden.answer = null;
      eden.sources = [];
      eden.pictures = [];
      eden.acts = [];
      eden.step = "";
      loadChats();
      break;
    case "notice":
      eden.notice = { text: show.text, needsKey: show.needs_key };
      break;
    case "instead":
      eden.instead = show.text;
      break;
    case "status":
      eden.look = show.look;
      eden.status = show.text;
      break;
    case "noted":
      eden.noted++;
      break;
    case "choices":
      eden.choices = show.choices;
      break;
    case "page":
      eden.view = show.page;
      break;
  }
}

/** Is Eden working, so that there is something to stop? */
export const working = () => ["thinking", "asking", "speaking"].includes(eden.look);

/** What was written, and the files that came with it. */
export function parts(text: string) {
  const [, said, names] = text.match(/^([^]*?)\n\n((?:Attached: .+(?:\n|$))+)$/) ?? ["", text, ""];
  return { text: said, files: names.split("\n").filter(Boolean).map((line) => line.slice(10)) };
}

/** Takes the message at this place in the chat back into the message box. */
export function writeAgain(place: number) {
  const message = eden.messages[place];
  const after = eden.messages.slice(place + 1);
  eden.edit = {
    ...parts(message.text),
    from: eden.messages.slice(0, place).filter((m) => m.mine).length,
    pictures: message.pictures,
    after: after.length,
    changes: after.flatMap((m) => m.acts).filter((act) => act.change !== null && !act.undone).length,
  };
}

/** Takes back what Eden has changed in a file. */
export async function undo(act: Act) {
  await invoke("undo", { id: act.change });
  act.undone = true;
}

/** Is this plugin switched on? */
export const on = (plugin: string) => !eden.choices?.plugins_off.includes(plugin);

let changes = 0;

/** Changes some of the choices, and saves them. */
export async function choose(change: Partial<Choices>) {
  if (!eden.choices) return;
  const before = $state.snapshot(eden.choices);
  const now = ++changes;
  eden.choices = { ...before, ...change };
  try {
    const saved = await invoke<Choices>("choose", { choices: { ...before, ...change } });
    // The user may have changed something else since.
    if (now === changes) eden.choices = saved;
  } catch (why) {
    if (now === changes) eden.choices = before;
    throw why;
  }
}

export function connect() {
  const channel = new core.Channel<Show>();
  channel.onmessage = receive;
  invoke("connect", { channel });
  invoke<Choices>("choices").then((choices) => (eden.choices = choices));
  invoke<Browsing | null>("browser_now").then((now) => now && receive({ kind: "browser", now }));
  loadKeys();
}

let jumpTo: number | null = null;

/** `message` is the one to show, if a search has found it. */
export function openChat(id: number | null, message: number | null = null) {
  eden.view = "chat";
  jumpTo = message;
  invoke("open_chat", { id });
}

let newIn: number | null = null;

/** Starts a new chat in a chat folder. */
export function newChatIn(folder: number) {
  eden.view = "chat";
  newIn = folder;
  invoke("new_chat_in", { folder });
}

/** The open chat is about this folder on the computer, or about none. */
export function workIn(name: string | null) {
  return invoke("work_in", { name });
}

export function openLink(url: string) {
  invoke("open_link", { url });
}

/** The browser and the sources share the side of the window. */
export function showBrowser() {
  eden.panel = null;
  eden.browser = true;
  eden.view = "chat";
}

/** Opens an address, or searches for words, beside the chat. */
export function browse(typed: string) {
  showBrowser();
  return invoke("browse", { typed });
}
