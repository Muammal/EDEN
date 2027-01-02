// What "/" and "@" offer in the message box.

import { eden, invoke, on, type Mention, type Mode, type Skill } from "./eden.svelte";
import { BACK, BELL, BOOKS, BULB, CALENDAR, GLOBE, LIST, NOTE, PAPER, PLUS, SCREEN, SKILLS, WINDOW } from "./icons";

export type Command = {
  name: string;
  about: string;
  icon: string;
  /** What comes after the command, for the hint. */
  rest?: string;
  mode?: Mode;
  /** What the message begins with instead of the command. */
  begin?: string;
  act?: "model" | "clear" | "undo" | "files" | "browser";
  skill?: Skill;
};

const all: (Command & { plugin?: string })[] = [
  { name: "plan", about: "Show me the steps first, and wait for my OK", icon: LIST, rest: "what to do", mode: "plan" },
  { name: "research", about: "Read several pages and compare them", icon: BOOKS, rest: "question", mode: "research", plugin: "web" },
  { name: "browse", about: "Answer from the web", icon: GLOBE, rest: "question", mode: "browse", plugin: "web" },
  { name: "browser", about: "Open the browser beside the chat", icon: WINDOW, act: "browser", plugin: "browser" },
  { name: "think", about: "Work it out in steps", icon: BULB, rest: "question", mode: "think" },
  { name: "remind", about: "Set a reminder", icon: BELL, rest: "what and when", begin: "Remind me: ", plugin: "reminders" },
  { name: "note", about: "Write something down in your notes", icon: NOTE, rest: "what", begin: "Write this down in my notes: ", plugin: "notes" },
  { name: "files", about: "Add pictures or documents", icon: PAPER, act: "files" },
  { name: "model", about: "Choose the model that answers", icon: SCREEN, act: "model" },
  { name: "undo", about: "Take back the last change to a file", icon: BACK, act: "undo" },
  { name: "clear", about: "Start a new chat", icon: PLUS, act: "clear" },
];

/** "Quiz me" can be written as /quiz-me. */
export const short = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-|-$/g, "");

export function commands(skills: Skill[]): Command[] {
  const own = all.filter((command) => !command.plugin || on(command.plugin));
  const taken = new Set(own.map((command) => command.name));
  const more = on("skills") ? skills.filter((skill) => skill.on && !taken.has(short(skill.name))) : [];
  return [...own, ...more.map((skill) => ({ name: short(skill.name), about: skill.about, icon: SKILLS, rest: skill.example, skill }))];
}

/** The commands that fit best come first. */
export function matching(list: Command[], typed: string) {
  const wanted = typed.toLowerCase();
  const begins = list.filter((command) => command.name.startsWith(wanted));
  return [...begins, ...list.filter((command) => !begins.includes(command) && command.name.includes(wanted))];
}

export type Target = Mention & { label: string; about: string; icon: string };

const two = (n: number) => String(n).padStart(2, "0");
const stamp = (day: Date) => `${day.getFullYear()}-${two(day.getMonth() + 1)}-${two(day.getDate())}`;

/** Today and the six days after it. */
function days(): Target[] {
  return Array.from({ length: 7 }, (_, i) => {
    const now = new Date(Date.now());
    const day = new Date(now.getFullYear(), now.getMonth(), now.getDate() + i);
    const label = i === 0 ? "today" : i === 1 ? "tomorrow" : day.toLocaleDateString("en", { weekday: "long" });
    return { kind: "day", name: stamp(day), label, about: day.toLocaleDateString("en", { weekday: "long", day: "numeric", month: "long" }), icon: CALENDAR };
  });
}

/** What "@" can point at with this text. A date such as 2027-03-05 works as well. */
export async function targets(typed: string): Promise<Target[]> {
  const wanted = typed.toLowerCase();
  const found = await invoke<{ files: string[]; notes: string[] }>("targets", { words: typed, place: eden.place });
  const date = /^\d{4}-\d\d-\d\d$/.test(typed) ? [{ kind: "day" as const, name: typed, label: typed, about: "In your calendar", icon: CALENDAR }] : [];
  const near = on("calendar") ? [...date, ...days().filter((day) => day.label.toLowerCase().startsWith(wanted))] : [];
  const files = found.files.map((name): Target => ({ kind: "file", name, label: name.slice(name.lastIndexOf("/") + 1), about: name.slice(0, name.lastIndexOf("/")), icon: PAPER }));
  const notes = found.notes.map((name): Target => ({ kind: "note", name, label: name, about: "Note", icon: NOTE }));
  // With nothing typed yet, a few of each.
  return typed ? [...near, ...notes, ...files].slice(0, 9) : [...near.slice(0, 2), ...notes.slice(0, 3), ...files.slice(0, 4)];
}
