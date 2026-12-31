// Everything the window knows, kept up to date by Eden.

import type { SunState } from "./identity/sun";

type Core = {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>;
  Channel: new <T>() => { onmessage: (message: T) => void };
};
const core: Core = (window as any).__TAURI__.core;
export const invoke = core.invoke;

export type Source = { title: string; url: string; text: string };
export type Thought = { title: string; text: string };
/** `pictures` are small copies, as addresses that contain the picture. */
export type Message = { mine: boolean; text: string; sources: Source[]; pictures: string[]; thoughts: Thought[] };
export type Skill = { id: string; name: string; group: string; about: string; example: string; text: string; on: boolean; own: boolean };
/** How Eden goes about the next answer. */
export type Mode = "auto" | "browse" | "research" | "think";
export type Chat = { id: number; title: string; updated: number };
export type Look = "waiting" | "listening" | "thinking" | "asking" | "speaking" | "muted" | "problem";
type Step = { tool: "search" | "read" | "weather" | "open" | "find" | "sound" | "screen" | "look" | "think" | "file" | "wait"; about: string };
export type Question = { title: string; detail: string; note: string; yes: string };
export type Deed = { at: number; what: string; outcome: string };

const pages = ["chat", "keys", "activity", "memory", "reminders", "voice", "folders", "skills", "about", "welcome"] as const;
export type Page = (typeof pages)[number];

type Show =
  | { kind: "opened"; id: number | null; messages: Message[]; answer: string | null; sources: Source[]; thoughts: Thought[] }
  | { kind: "request"; id: number; text: string; pictures: string[] }
  | { kind: "thoughts"; thoughts: Thought[] }
  | { kind: "delta"; text: string }
  | { kind: "step"; step: Step }
  | { kind: "sources"; sources: Source[] }
  | { kind: "ask"; id: number; question: Question; number: number | null }
  | { kind: "settled" }
  | { kind: "done" }
  | { kind: "notice"; text: string; needs_key: boolean }
  | { kind: "status"; look: Look; text: string }
  | { kind: "noted" }
  | { kind: "page"; page: Page };

export const eden = $state({
  id: null as number | null,
  messages: [] as Message[],
  /** The answer that is being written, or null. */
  answer: null as string | null,
  sources: [] as Source[],
  /** The steps to the answer that is being written. */
  thoughts: [] as Thought[],
  step: "",
  /** What Eden may only do once the user allows it. With a number, "allow" and the number may be said instead of clicking. */
  ask: null as { id: number; question: Question; number: number | null } | null,
  notice: null as { text: string; needsKey: boolean } | null,
  look: "waiting" as Look,
  status: "",
  /** How loud the microphone is while Eden listens, from 0 to 1. */
  level: 0,
  chats: [] as Chat[],
  view: pages.find((page) => location.hash === `#${page}`) ?? ((localStorage.getItem("welcomed") ? "chat" : "welcome") as Page),
  /** Counts up when memories or reminders have changed. */
  noted: 0,
  /** Sources in the side panel, or null when it is closed. */
  panel: null as Source[] | null,
  /** Is there any language model, through a key or on this computer? */
  canAnswer: true,
  /** The skill for the next message. */
  skill: null as Skill | null,
  aloud: localStorage.getItem("aloud") === "yes",
});

export async function loadChats() {
  eden.chats = await invoke<Chat[]>("chats");
}

export async function loadKeys() {
  const all = await invoke<{ id: string; saved: boolean }[]>("key_status");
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
      eden.messages = show.messages;
      eden.answer = show.answer;
      eden.sources = show.sources;
      eden.thoughts = show.thoughts;
      eden.step = "";
      eden.notice = null;
      eden.panel = null;
      loadChats();
      break;
    case "request":
      eden.id = show.id;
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
    case "ask":
      eden.ask = { id: show.id, question: show.question, number: show.number };
      eden.view = "chat";
      break;
    case "settled":
      eden.ask = null;
      break;
    case "done":
      if (eden.answer?.trim()) {
        eden.messages.push({ mine: false, text: eden.answer, sources: eden.sources, pictures: [], thoughts: eden.thoughts });
      }
      eden.answer = null;
      eden.sources = [];
      eden.thoughts = [];
      eden.step = "";
      loadChats();
      break;
    case "notice":
      eden.notice = { text: show.text, needsKey: show.needs_key };
      break;
    case "status":
      eden.look = show.look;
      eden.status = show.text;
      break;
    case "noted":
      eden.noted++;
      break;
    case "page":
      eden.view = show.page;
      break;
  }
}

export function connect() {
  const channel = new core.Channel<Show>();
  channel.onmessage = receive;
  invoke("connect", { channel });
  loadKeys();
}

export function openChat(id: number | null) {
  eden.view = "chat";
  invoke("open_chat", { id });
}

export function openLink(url: string) {
  invoke("open_link", { url });
}
