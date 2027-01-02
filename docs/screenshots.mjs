// Takes the pictures in docs/images from the real window, with sample content.
// Eden itself does not run for this, and nothing of the user's is read: a small
// script in the page answers in its place.
//
//     node ui/build.mjs
//     node docs/screenshots.mjs [path of Chrome or Edge]
//
// With DRAWN=1 it only makes the banner and the diagram, which is quicker.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const ui = join(here, "../app/ui");
const out = join(here, "images");
const browser = process.argv[2] ?? "C:/Program Files/Google/Chrome/Application/chrome.exe";
const source = (file) => readFileSync(join(here, "../app/src", file), "utf8");
mkdirSync(out, { recursive: true });

// The lists of plugins, skills and connectors are the ones in Eden.
const strings = "\"((?:[^\"\\\\]|\\\\.)*)\"";
const groups = (file) => Object.fromEntries([...source(file).matchAll(/^const ([A-Z_]+): &str = "(.+)";/gm)].map((m) => [m[1], m[2]]));
const plugins = [...source("plugins.rs").matchAll(new RegExp(`id: ${strings},\\s+name: ${strings},\\s+group: ([A-Z_]+),\\s+about: ${strings},\\s+example: ${strings},\\s+page: ${strings},\\s+tools: &\\[([^]*?)\\],\\s+adds: (\\d+)`, "g"))].map(([, id, name, group, about, example, page, tools, adds]) => ({
  id, name, group: groups("plugins.rs")[group], about, example, page, adds: Number(adds),
  tools: [...tools.matchAll(new RegExp(`tool\\(${strings}, ${strings}, (\\w+)\\)`, "g"))].map((m) => ({ name: m[2], asks: m[3].toLowerCase() })),
}));
const skills = [...source("shelf.rs").matchAll(/include_str!\("\.\.\/skills\/(\w+)\.md"\)/g)].map(([, id]) => {
  const [head, ...text] = source(`../skills/${id}.md`).split(/\r?\n\r?\n/);
  const line = (key) => head.match(new RegExp(`^${key}: (.*)$`, "m"))[1].trim();
  return { id, name: line("name"), group: line("group"), about: line("about"), example: line("example"), on: id !== "error", own: false, adds: 15, brings: Math.ceil(text.join("\n\n").length / 4) };
});
skills.unshift({ id: "own-1", name: "Weekly report", group: "Your own", about: "Turns my notes into a report for my team", example: "", on: true, own: true, adds: 14, brings: 90 });
const connected = { gmail: 14, "google-calendar": 9, notion: 16 };
const connectors = [...source("connectors.rs").matchAll(new RegExp(`kind\\(\\s+${strings},\\s+${strings},\\s+([A-Z_]+),\\s+${strings},\\s+Way::(\\w+)`, "g"))].map(([, id, name, group, about, way]) => ({
  id, name, group: groups("connectors.rs")[group], about, connected: id in connected, on: id in connected,
  way: { Open: "open", SignIn: "sign_in", Google: "google", Token: "token", Microsoft: "program" }[way],
  tools: Array.from({ length: connected[id] ?? 0 }, (_, i) => [`Tool ${i + 1}`, i % 3 !== 0]),
}));
if (plugins.length < 14 || skills.length < 13 || connectors.length < 24) throw new Error(`Only ${plugins.length} plugins, ${skills.length} skills and ${connectors.length} connectors were found`);

/** Runs in the page before anything of Eden. */
function pretend(plugins, skills, connectors) {
  // It is always the same Wednesday morning.
  const [Real, now] = [Date, new Date(2027, 0, 13, 9, 41).getTime()];
  window.Date = class extends Real {
    constructor(...all) { super(...(all.length ? all : [now])); }
    static now() { return now; }
  };
  const at = (day, hour, minute = 0) => new Real(2027, 0, day, hour, minute).getTime() / 1000;
  const event = (title, day, from, to, place = "", calendar = "") => ({ title, start: at(day, Math.floor(from), (from % 1) * 60), end: at(day, Math.floor(to), (to % 1) * 60), all_day: false, place, own: calendar ? null : 1, calendar });
  const whole = (title, day, days, calendar) => ({ title, start: at(day, 0), end: at(day + days, 0), all_day: true, place: "", own: null, calendar });
  const chat = (id, title, folder = null, pinned = false) => ({ id, title, updated: at(13, 9) - id * 700, pinned, folder });
  const answers = {
    chats: [chat(1, "How does a heat pump work?"), chat(2, "Plan the week"), chat(3, "Dinner with what is in the fridge"), chat(4, "Notes on photosynthesis", 1), chat(5, "Quiz: cell biology", 1), chat(6, "Trip to Lisbon", null, true)],
    chat_folders: [{ id: 1, name: "Biology" }],
    services: [], usage: [], folders: [["Documents", "D:\\Documents"]], can_answer: true, hearing: { level: 0 },
    chat_models: { chosen: "auto", services: [], local: [], ollama: true },
    choices: { name: "Ada", home: "Lisbon", about_me: "", answers: "normal", text_size: 1, island: true, sounds: true, speak_reminders: true, event_minutes: 10, claude: true, plugins_off: ["money"], keep_listening: true, quiet_seconds: 10, briefing: "07:30", check_updates: true },
    plugins, skills, habits: { "skill:quiz": { count: 4, last: at(12, 18, 5), problems: [] }, "plugin:calendar": { count: 23, last: at(13, 8, 50), problems: [] } },
    connectors: { all: connectors, google: true, node: true }, claude_command: "claude mcp add --scope user eden -- \"C:\\Program Files\\Eden\\eden.exe\" --mcp",
    calendars: [{ slot: 1, name: "Work", problem: null }, { slot: 2, name: "Family", problem: null }],
    events: [event("Team", 4, 10, 11, "", "Work"), event("Gym", 5, 18, 19), whole("Talks", 6, 3, "Work"), event("Team", 11, 10, 11, "", "Work"), event("Gym", 12, 18, 19),
      event("Dentist", 13, 11.5, 12, "12 Hill Road"), event("Lunch with Grace", 13, 13, 14, "Café Central"), event("Project review", 13, 16, 17, "Room 4", "Work"), event("Bank", 15, 9, 9.5), whole("Birthday", 16, 1, "Family"),
      event("Team", 18, 10, 11, "", "Work"), event("Gym", 19, 18, 19), event("Library", 21, 17, 18), event("Team", 25, 10, 11, "", "Work"), event("Gym", 26, 18, 19), whole("Lisbon", 28, 4, "Family")],
    reminders: [], focus: null, hotkeys: [], memories: [],
    notes: [
      { id: 1, title: "Shopping", text: "Milk\nEggs\nCoffee beans\nLemons\nBread", changed: at(13, 9) },
      { id: 2, title: "Ideas for the talk", text: "Begin with the question, not the answer.\nOne picture for each point.\nEnd with something to try at home.", changed: at(12, 20) },
      { id: 3, title: "Lisbon", text: "Tram 28 early in the morning\nTile museum\nDay trip to Sintra\nBook the restaurant", changed: at(11, 21) },
      { id: 4, title: "Books to read", text: "The Left Hand of Darkness\nInvisible Cities\nThe Periodic Table", changed: at(9, 18) },
      { id: 5, title: "Balcony", text: "Basil needs more light.\nRepot the fig tree in March.", changed: at(7, 12) },
    ],
  };
  localStorage.setItem("welcomed", "yes");
  window.__TAURI__ = { core: { Channel: class { constructor() { window.__line = this; } }, invoke: async (command) => structuredClone(answers[command] ?? null) } };
}

const kinds = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".woff2": "font/woff2" };
const server = createServer((request, response) => {
  const path = new URL(request.url, "http://x").pathname;
  const file = normalize(join(ui, path === "/" ? "index.html" : decodeURIComponent(path)));
  if (!file.startsWith(normalize(ui)) || !existsSync(file)) return response.writeHead(404).end();
  response.writeHead(200, { "content-type": kinds[extname(file)] ?? "application/octet-stream" });
  response.end(readFileSync(file));
}).listen(0, "127.0.0.1");
await new Promise((ready) => server.once("listening", ready));

const profile = mkdtempSync(join(tmpdir(), "eden-pictures-"));
const chrome = spawn(browser, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--disable-sync", "--disable-extensions", "--hide-scrollbars", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const port = await new Promise((found) => chrome.stderr.on("data", (text) => { const m = String(text).match(/127\.0\.0\.1:(\d+)/); if (m) found(m[1]); }));
const page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page");
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((open) => (socket.onopen = open));
let count = 0;
const waiting = new Map();
socket.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.method === "Runtime.exceptionThrown") console.log("In the page:", m.params.exceptionDetails.exception?.description); waiting.get(m.id)?.(m.result); };
const send = (method, params = {}) => new Promise((done) => { waiting.set(++count, done); socket.send(JSON.stringify({ id: count, method, params })); });
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const js = async (expression) => (await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true })).result?.value;
await send("Page.enable");
await send("Runtime.enable");
const pretending = await send("Page.addScriptToEvaluateOnNewDocument", { source: `if (location.protocol === "http:") (${pretend})(${JSON.stringify(plugins)}, ${JSON.stringify(skills)}, ${JSON.stringify(connectors)})` });

const [WIDE, HIGH, SCALE] = [1160, 800, 2];
async function open(view, scheme = "light", high = HIGH) {
  await send("Emulation.setDeviceMetricsOverride", { width: WIDE, height: high, deviceScaleFactor: SCALE, mobile: false });
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
  await send("Page.navigate", { url: "about:blank" });
  await send("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/#${view}` });
  await sleep(900);
}
const tell = (...all) => js(`for (const m of ${JSON.stringify(all)}) window.__line.onmessage(m)`);

/** Saves the window with round corners and a thin edge, so that it stands out on any page. */
async function save(name) {
  const picture = (await send("Page.captureScreenshot")).data;
  await send("Page.navigate", { url: "about:blank" });
  await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
  await js(`document.body.style.margin = 0; const i = new Image(); i.src = "data:image/png;base64,${picture}"; i.style.cssText = "display:block;width:100vw;height:100vh;box-sizing:border-box;border-radius:16px;border:1.5px solid rgb(141 105 0 / .45)"; document.body.append(i); i.decode()`);
  await write(`${name}.webp`);
  await send("Emulation.setDefaultBackgroundColorOverride");
}

async function write(file) {
  const kind = extname(file).slice(1);
  const { data } = await send("Page.captureScreenshot", { format: kind, ...(kind === "webp" && { quality: 88 }) });
  writeFileSync(join(out, file), Buffer.from(data, "base64"));
  console.log(file, Math.round(data.length * 0.75 / 1024), "KB");
}

const identity = join(ui, "../../ui/src/identity");
const font = (weight) => `@font-face{font-family:Eden;font-weight:${weight};src:url(data:font/woff2;base64,${readFileSync(join(identity, `fonts/plus-jakarta-sans-latin-${weight}-normal.woff2`)).toString("base64")})}`;

/** Draws a page of its own, without Eden's window. */
async function draw(file, html, width, height) {
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: file.endsWith("png") ? 1 : 2, mobile: false });
  await send("Page.navigate", { url: "about:blank" });
  await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
  await js(`document.body.innerHTML = ${JSON.stringify(html)}; document.fonts.ready.then(() => 1)`);
  await sleep(300);
  await write(file);
  await send("Emulation.setDefaultBackgroundColorOverride");
}

/** How a request goes through Eden. */
async function diagram(scheme) {
  const [panel, text, soft, line] = scheme === "dark" ? ["#2F2B1C", "#FFFFFF", "#FFE04A", "#F9C106"] : ["#FFF7C4", "#12110A", "#8D6900", "#8D6900"];
  const [W, H] = [184, 76];
  const box = (x, y, title, about, gold) => `<g transform="translate(${x} ${y})"><rect width="${W}" height="${H}" rx="20" fill="${gold ? "#F9C106" : panel}"/><text x="${W / 2}" y="33" font-weight="600" fill="${gold ? "#12110A" : text}">${title}</text><text x="${W / 2}" y="57" font-size="15" fill="${gold ? "#12110A" : soft}">${about}</text></g>`;
  const way = (d, both) => `<path d="${d}" marker-end="url(#to)"${both ? ' marker-start="url(#to)"' : ""}/>`;
  const label = (x, y, words) => `<text x="${x}" y="${y}" font-size="15" fill="${soft}">${words}</text>`;
  const svg = `<svg width="1160" height="430" viewBox="0 0 1160 430" font-family="Eden" font-size="17" text-anchor="middle" style="display:block">
    <defs><marker id="to" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse"><path d="M1 1 8 5 1 9" fill="none" stroke="${line}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></marker></defs>
    <g fill="none" stroke="${line}" stroke-width="2.5" stroke-linejoin="round" stroke-linecap="round">
      ${way("M194 88H244")}${way("M438 88H488")}${way("M682 88H732")}${way("M930 88H972", true)}
      ${way("M98 50V34Q98 20 112 20H814Q828 20 828 34V44")}
      ${way("M768 126V138Q768 150 756 150H594Q582 150 582 162V176")}${way("M490 220H112Q98 220 98 206V134")}
      ${way("M828 126V176")}${way("M828 258V308")}${way("M920 220H1056Q1070 220 1070 234V308")}${way("M682 352H730")}
    </g>
    ${box(8, 50, "You", "speak or type")}${box(250, 50, "Wake word", "always listening")}${box(494, 50, "Speech", "loaded when needed")}${box(738, 50, "Conversation", "decides what to do")}${box(976, 50, "Language model", "cloud or local")}
    ${box(490, 182, "Voice", "loaded when needed")}${box(736, 182, "“May I?”", "for what matters", true)}
    ${box(494, 314, "Claude", "if you allow it")}${box(736, 314, "On this computer", "calendar, files, apps")}${box(976, 314, "Your services", "Gmail, Notion, …")}
    ${label(460, 12, "typed messages")}${label(294, 210, "spoken answer")}${label(706, 340, "MCP")}${label(1100, 285, "MCP")}
  </svg>`;
  await draw(`how-${scheme}.webp`, `<style>${font(400)}${font(600)}body{margin:0}</style>${svg}`, 1160, 400);
}

/** The sun rises behind the logo. Colours, typeface and logo are Eden's own. */
async function banner(file, width, height, radius) {
  const logo = readFileSync(join(identity, "logo.svg"), "utf8");
  const rays = Array.from({ length: 10 }, (_, i) => `<line x1="120" y1="48" x2="120" y2="24" transform="rotate(${i * 36} 120 120)"/>`).join("");
  const sun = `<svg class="sun" viewBox="16 16 208 208" fill="#F9C106" stroke="#F9C106" stroke-width="16" stroke-linecap="round">${rays}<circle cx="120" cy="120" r="48" stroke="none"/></svg>`;
  const html = `<style>${font(400)}${font(800)}
    body{margin:0;font-family:Eden}
    main{position:relative;box-sizing:border-box;width:${width}px;height:${height}px;padding:0 72px;overflow:hidden;background:#12110A;color:#fff;border-radius:${radius}px;display:grid;align-content:center;justify-items:start}
    .logo svg{display:block;height:60px;width:auto} h1{font-weight:800;font-size:54px;line-height:1.2;margin:30px 0 12px;max-width:620px} p{font-size:23px;line-height:1.6;margin:0;color:#FFE04A}
    .sun{position:absolute;width:620px;right:-30px;top:${height - 330}px}</style>
    <main><div class="logo">${logo}</div><h1>The voice assistant that asks first.</h1><p>Say “Hey Eden”, on Windows.</p>${sun}</main>`;
  await draw(file, html, width, height);
}

const said = (mine, text, more = {}) => ({ mine, text, sources: [], pictures: [], acts: [], ...more });
const act = (kind, title, about, ms = 0, more = {}) => ({ kind, title, about, detail: "-", diff: false, state: "done", ms, at: 0, steps: [], done: 0, change: null, undone: false, ...more });
const sources = [
  { title: "Heat pump", url: "https://en.wikipedia.org/wiki/Heat_pump", text: "" },
  { title: "Heat Pump Systems", url: "https://www.energy.gov/energysaver/heat-pump-systems", text: "" },
  { title: "The Future of Heat Pumps", url: "https://www.iea.org/reports/the-future-of-heat-pumps", text: "" },
];
const heat = [
  said(true, "How does a heat pump work, and is it worth it in a cold place?"),
  said(false, "A heat pump **moves** heat instead of making it, like a fridge that runs backwards [1].\n\n1. A cold liquid takes up heat outside and turns into gas.\n2. A compressor squeezes the gas, which makes it hot.\n3. The hot gas gives its heat to your home and turns liquid again.\n\nFor each unit of electricity you get about **three to four units of heat** [3]. That falls when it is very cold outside, but models for cold climates still work well below freezing [2]. Good insulation matters more than the model.", {
    sources, acts: [act("web", "Search the web", "heat pump cold climate efficiency", 1400), ...sources.map((s) => act("web", "Read", s.url, 700))],
  }),
];
const library = `<div style="position:absolute;inset:4px;text-align:left;box-sizing:border-box;padding:36px;background:#fff;color:#1d2a3a;font:17px/1.6 Georgia,serif"><b style="font-size:32px">Hill Road Library</b><p style="margin:10px 0 26px">Quiet desks, warm rooms and 40,000 books.</p><b style="font-size:21px">Opening hours</b><p style="margin:6px 0 26px">Monday to Friday 8:00 to 20:00<br>Saturday 10:00 to 16:00<br>Sunday closed</p><b style="font-size:21px">Reserve a desk</b><div style="display:flex;gap:14px;margin-top:16px;font-family:Arial,sans-serif;font-size:15px">${["Thursday", "Friday", "Saturday"].map((day, i) => `<span style="padding:10px 18px;border:1px solid #1d2a3a;border-radius:4px${i === 2 ? ";outline:4px solid #F9C106;outline-offset:4px;box-shadow:0 0 0 10px #12110A" : ""}">${day}</span>`).join("")}</div></div>`;
const opened = (id, messages) => ({ kind: "opened", id, messages, answer: null, sources: [], acts: [], since: null, place: null });

const which = "Which kind of heat pump is the most efficient?";
for (const scheme of process.env.DRAWN ? [] : ["light", "dark"]) {
  await open("chat", scheme);
  await tell(opened(1, heat));
  await sleep(500);
  await save(`chat-${scheme}`);

  await open("chat", scheme);
  await tell(opened(1, []), { kind: "request", id: 1, text: which, pictures: [] }, { kind: "status", look: "thinking", text: "thinking" },
    { kind: "act", number: 0, act: act("web", "Search the web", "heat pump types efficiency", 0, { state: "running", detail: "" }) },
    { kind: "step", step: { tool: "search", about: "heat pump types efficiency" } },
    { kind: "found", found: { about: which, pictures: false, cards: sources.map(({ title, url }) => ({ title, url, picture: null })) }, fresh: true });
  await sleep(900);
  await save(`search-${scheme}`);

  await open("chat", scheme);
  await tell(opened(2, [said(true, "Tell Grace that I will be ten minutes late")]), { kind: "status", look: "asking", text: "" },
    { kind: "ask", id: 1, number: null, question: { title: "Let Eden use “Create draft” in Gmail?", detail: "to: grace@example.com\nsubject: Lunch today\nbody: Hi Grace, I will be ten minutes late. See you at Café Central!", note: "This can change, send or delete something there.", yes: "Allow", diff: false, steps: [], click: true, always: "" } });
  await sleep(1500);
  await save(`approval-${scheme}`);

  // A larger job: the plan, what was done, and the change that Eden asks about.
  await open("chat", scheme, 940);
  await tell(opened(4, []), { kind: "request", id: 4, text: "Check my notes on photosynthesis and correct what is wrong", pictures: [] }, { kind: "status", look: "asking", text: "" },
    { kind: "act", number: 0, act: act("plan", "Plan", "", 0, { state: "running", detail: "", steps: ["Read the two notes", "Look up what is unclear", "Correct the notes"], done: 2 }) },
    { kind: "act", number: 1, act: act("file", "Read", "Biology/light.md", 120) }, { kind: "act", number: 2, act: act("file", "Read", "Biology/dark.md", 90) },
    { kind: "act", number: 3, act: act("web", "Search the web", "where does the oxygen in photosynthesis come from", 1600) },
    { kind: "ask", id: 2, number: null, question: { title: "Change Biology/light.md?", detail: "  # Light reactions\n- The oxygen comes from carbon dioxide.\n+ The oxygen comes from water.", note: "You can undo this later.", yes: "Change", diff: true, steps: [], click: false, always: "changing notes in “Biology”" } });
  await sleep(1500);
  await save(`work-${scheme}`);

  // The page is drawn here: in Eden it is another program's.
  await open("chat", scheme);
  await js(`localStorage.setItem("browser", "0.56")`);
  const browsing = { url: "https://library.example/opening-hours", title: "Hill Road Library", loading: false, back: true, forward: false, full: false, working: true };
  await tell(opened(5, []), { kind: "browser", now: browsing }, { kind: "request", id: 5, text: "Look up when the library opens on Saturday and reserve a desk", pictures: [] }, { kind: "status", look: "thinking", text: "" },
    { kind: "act", number: 0, act: act("web", "Show", "library.example", 400) }, { kind: "act", number: 1, act: act("web", "Work on", "library.example", 0, { state: "running" }) }, { kind: "step", step: { tool: "screen", about: "Press “Saturday”" } });
  await js(`document.querySelector(".beside .page").style.position = "relative"; document.querySelector(".beside .page").innerHTML = ${JSON.stringify(library)}`);
  await sleep(900);
  await save(`browser-${scheme}`);

  await open("chat", scheme);
  const file = (name, change) => act("file", "Create", name, 300, { file: name, change });
  await tell(opened(6, [said(true, "Plan our trip to Lisbon: a page with the days, the costs in Excel, and slides to show my family"), said(false, "All three are ready. The costs come to 1,240 euros for three people, and the totals in the table follow when you change a number.", { acts: [file("Lisbon.docx", 1), file("Lisbon costs.xlsx", 2), file("Lisbon slides.pptx", 3)] })]));
  await sleep(500);
  await save(`documents-${scheme}`);

  for (const view of ["calendar", "notes", "skills", "plugins", "connectors"]) {
    await open(view, scheme);
    await tell(opened(null, []));
    await sleep(300);
    await save(`${view}-${scheme}`);
  }
}
for (const scheme of ["light", "dark"]) await diagram(scheme);
await banner("banner.webp", 1280, 400, 20);
// For the settings of the repository on GitHub, which takes no WebP.
await banner("social.png", 1280, 640, 0);

socket.close();
chrome.kill();
server.close();
await sleep(500);
rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 });
