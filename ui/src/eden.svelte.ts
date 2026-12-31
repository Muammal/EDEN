// Everything the window knows, kept up to date by Eden.

import type { SunState } from "./identity/sun";

type Core = {
  invoke<T>(command: string, args?: Record<string, unknown> | Uint8Array, options?: { headers: Record<string, string> }): Promise<T>;
  Channel: new <T>() => { onmessage: (message: T) => void };
};
const core: Core = (window as any).__TAURI__.core;
export const invoke = core.invoke;

export type Source = { title: string; url: string; text: string };
export type Thought = { title: string; text: string };
/** `pictures` are small copies, as addresses that contain the picture. */
export type Message = { mine: boolean; text: string; sources: Source[]; pictures: string[]; thoughts: Thought[] };
/** What a search has found, for the island. `pictures` is true when they are the answer. */
export type Found = { about: string; pictures: boolean; cards: { title: string; url: string; picture: string | null }[] };
export type Skill = { id: string; name: string; group: string; about: string; example: string; text: string; on: boolean; own: boolean };
/** How Eden goes about the next answer. */
export type Mode = "auto" | "browse" | "research" | "think";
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
export type Plugin = { id: string; name: string; group: string; about: string; example: string; page: string };
/** A service that Eden can be connected to. Each tool has its name, and whether it only reads. */
export type Connector = { id: string; name: string; group: string; about: string; way: "open" | "sign_in" | "google" | "token" | "program" | "own"; connected: boolean; on: boolean; tools: [string, boolean][] };
/** Text that is selected in another app. */
export type Selected = { app: string; text: string };
/** A chat in which something was found, and the message it is in. */
export type Hit = { chat: number; title: string; text: string; message: number | null };
/** A service that a key opens. */
export type Service = { id: string; name: string; about: string; free: boolean; search: boolean; saved: boolean; model: string };
export type Theme = "system" | "light" | "dark";
export type Look = "waiting" | "listening" | "thinking" | "asking" | "speaking" | "muted" | "problem";
type Step = { tool: "search" | "pictures" | "read" | "weather" | "open" | "find" | "sound" | "screen" | "look" | "think" | "file" | "wait" | "calendar" | "offline" | "money" | "service"; about: string };
export type Question = { title: string; detail: string; note: string; yes: string };
export type Deed = { at: number; what: string; outcome: string };

const pages = ["chat", "keys", "local", "activity", "memory", "reminders", "voice", "folders", "skills", "about", "welcome", "settings", "calendar", "notes", "plugins", "connectors"] as const;
export type Page = (typeof pages)[number];

type Show =
  | { kind: "opened"; id: number | null; messages: Message[]; answer: string | null; sources: Source[]; thoughts: Thought[]; place: string | null }
  | { kind: "place"; place: string | null }
  | { kind: "selected"; selected: Selected | null }
  | { kind: "draft"; app: string }
  | { kind: "request"; id: number; text: string; pictures: string[] }
  | { kind: "thoughts"; thoughts: Thought[] }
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
  /** The steps to the answer that is being written. */
  thoughts: [] as Thought[],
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
  theme: (localStorage.getItem("theme") ?? "system") as Theme,
  view: pages.find((page) => location.hash === `#${page}`) ?? ((localStorage.getItem("welcomed") ? "chat" : "welcome") as Page),
  /** Counts up when memories or reminders have changed. */
  noted: 0,
  /** Sources in the side panel, or null when it is closed. */
  panel: null as Source[] | null,
  /** Is there any language model, through a key or on this computer? */
  canAnswer: true,
  /** Counts up when a key or a model on this computer has changed. */
  models: 0,
  /** The skill for the next message. */
  skill: null as Skill | null,
  aloud: localStorage.getItem("aloud") === "yes",
});

export async function loadChats() {
  [eden.chats, eden.chatFolders] = await Promise.all([invoke<Chat[]>("chats"), invoke<ChatFolder[]>("chat_folders")]);
}

/** Also before the first page is drawn, so that it does not flash. */
export function setTheme(theme: Theme) {
  eden.theme = theme;
  localStorage.setItem("theme", theme);
  if (theme === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
}
setTheme(eden.theme);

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
      eden.thoughts = show.thoughts;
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
      eden.messages.push({ mine: true, text: show.text, sources: [], pictures: show.pictures, thoughts: [] });
      eden.answer = "";
      eden.sources = [];
      eden.thoughts = [];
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
    case "thoughts":
      eden.thoughts = show.thoughts;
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
      if (eden.answer?.trim()) {
        eden.messages.push({ mine: false, text: eden.answer, sources: eden.sources, pictures: eden.pictures, thoughts: eden.thoughts });
      }
      eden.answer = null;
      eden.sources = [];
      eden.pictures = [];
      eden.thoughts = [];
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

/** Is this plugin switched on? */
export const on = (plugin: string) => !eden.choices?.plugins_off.includes(plugin);

/** Changes some of the choices, and saves them. */
export async function choose(change: Partial<Choices>) {
  if (!eden.choices) return;
  const before = $state.snapshot(eden.choices);
  eden.choices = { ...before, ...change };
  try {
    eden.choices = await invoke<Choices>("choose", { choices: { ...before, ...change } });
  } catch (why) {
    eden.choices = before;
    throw why;
  }
}

export function connect() {
  const channel = new core.Channel<Show>();
  channel.onmessage = receive;
  invoke("connect", { channel });
  invoke<Choices>("choices").then((choices) => (eden.choices = choices));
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
