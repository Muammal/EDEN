// The words for the lines of the log.

import type { Act } from "./eden.svelte";

/** While Eden does it, and afterwards. */
const verbs: Record<string, [string, string]> = {
  Add: ["Adding", "Added"],
  Cancel: ["Cancelling", "Cancelled"],
  Change: ["Changing", "Changed"],
  Check: ["Checking", "Checked"],
  Control: ["Controlling", "Controlled"],
  Convert: ["Converting", "Converted"],
  Create: ["Creating", "Created"],
  Cross: ["Crossing", "Crossed"],
  Forget: ["Forgetting", "Forgot"],
  Go: ["Going", "Went"],
  Look: ["Looking", "Looked"],
  Minimize: ["Minimizing", "Minimized"],
  Mute: ["Muting", "Muted"],
  Open: ["Opening", "Opened"],
  Point: ["Pointing", "Pointed"],
  Press: ["Pressing", "Pressed"],
  Read: ["Reading", "Read"],
  Remember: ["Remembering", "Remembered"],
  Remove: ["Removing", "Removed"],
  Research: ["Researching", "Researched"],
  Scroll: ["Scrolling", "Scrolled"],
  Search: ["Searching", "Searched"],
  Set: ["Setting", "Set"],
  Show: ["Showing", "Showed"],
  Skip: ["Skipping", "Skipped"],
  Start: ["Starting", "Started"],
  Stop: ["Stopping", "Stopped"],
  Switch: ["Switching", "Switched"],
  Take: ["Taking", "Took"],
  Turn: ["Turning", "Turned"],
  Unmute: ["Unmuting", "Unmuted"],
  Use: ["Using", "Used"],
  Work: ["Working", "Worked"],
  Write: ["Writing", "Wrote"],
  Zoom: ["Zooming", "Zoomed"],
};

/** "Search the web" becomes "Searching the web" or "Searched the web". What did not happen stays as it is. */
export function said(act: Act) {
  if (act.kind === "think" || act.kind === "you" || act.kind === "plan") return act.title;
  const [verb, ...rest] = act.title.split(" ");
  const form = act.state === "running" ? 0 : act.state === "done" ? 1 : -1;
  return [verbs[verb]?.[form] ?? verb, ...rest].join(" ");
}

export function length(ms: number) {
  if (ms < 100) return "";
  if (ms < 9950) return `${(ms / 1000).toFixed(1)} s`;
  const s = Math.round(ms / 1000);
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`;
}

export type Row = { first: Act; acts: Act[]; title: string };

/** The same thing done several times in a row is one line: "Read 3 files". */
export function rows(acts: Act[]) {
  const all: Row[] = [];
  const merges = (act: Act) => act.state === "done" && act.change === null && !["think", "you", "plan", "quick"].includes(act.kind) && act.title !== "Work on";
  for (const act of acts) {
    const last = all.at(-1);
    if (last && merges(last.first) && merges(act) && last.first.kind === act.kind && last.first.title === act.title) last.acts.push(act);
    else all.push({ first: act, acts: [act], title: "" });
  }
  for (const row of all) {
    const first = row.first;
    const count = row.acts.length;
    const what = first.title === "Read" || first.title === "Show" ? ` ${count} ${first.kind === "web" ? "pages" : "files"}` : ` ${count} times`;
    row.title = said(first) + (count > 1 ? what : "");
  }
  return all;
}

/** How many lines a change adds and takes away. */
export function counted(diff: string) {
  const lines = diff.split("\n");
  const [added, gone] = [lines.filter((l) => l.startsWith("+ ")).length, lines.filter((l) => l.startsWith("- ")).length];
  return [added && `+${added}`, gone && `−${gone}`].filter(Boolean).join(" ");
}
