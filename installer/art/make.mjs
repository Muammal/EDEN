// Draws the pictures of Setup: the sun at four heights, the buttons and the
// switch, each for 100, 125, 150 and 200 % scaling. Only needed after a change
// to them. The path of Chrome or Edge can be given as an argument.
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const browser = process.argv[2] ?? "C:/Program Files/Google/Chrome/Application/chrome.exe";
const font = readFileSync(join(here, "../fonts/Eden-Bold.ttf")).toString("base64");
const sun = readFileSync(join(here, "sun.svg"), "utf8");

const WIDE = 260, HIGH = 440, SUN = 236;
const button = (text, width, gold) => ({ width, height: 44, html: `<b class="${gold ? "gold" : "quiet"}">${text}</b>` });
const pictures = {
  // All sizes are multiples of 4, so that they stay whole at 125 %.
  // The sun rises from the edge below as Setup goes on.
  ...Object.fromEntries([440, 366, 292, 196].map((y, i) => [`sun${i + 1}`, { width: WIDE, height: HIGH, html: `<div class="sky"><i style="top:${y - SUN / 2}px">${sun}</i></div>` }])),
  continue: button("Continue", 132, true),
  install: button("Install", 120, true),
  update: button("Update", 120, true),
  start: button("Start Eden", 148, true),
  back: button("Back", 96),
  cancel: button("Cancel", 108),
  close: button("Close", 100),
  change: button("Change", 112),
  uninstall: button("Uninstall", 136),
  on: { width: 52, height: 32, html: `<u class="on"></u>` },
  off: { width: 52, height: 32, html: `<u></u>` },
};

// All on one sheet, one below the other, then cut apart by build.mjs.
let y = 0;
const places = {};
let body = "";
for (const [name, p] of Object.entries(pictures)) {
  places[name] = [y, p.width, p.height];
  body += `<section style="top:${y}px;width:${p.width}px;height:${p.height}px">${p.html}</section>`;
  y += p.height;
}
const page = `<!doctype html><meta charset="utf-8"><style>
@font-face { font-family: Eden; font-weight: 700; src: url(data:font/ttf;base64,${font}); }
* { margin: 0; box-sizing: border-box; }
body { background: #12110a; font: 700 16px/1 Eden; -webkit-font-smoothing: antialiased; }
section { position: absolute; left: 0; overflow: hidden; }
b { display: grid; place-items: center; height: 100%; border-radius: 99px; }
.gold { background: #f9c106; color: #12110a; }
.quiet { background: #2f2b1c; color: #fff; }
.sky { position: relative; height: 100%; background: #2f2b1c; }
.sky i { position: absolute; left: ${(WIDE - SUN) / 2}px; }
.sky svg { display: block; }
.sky i > svg { width: ${SUN}px; height: ${SUN}px; }
u { display: block; position: relative; height: 100%; border-radius: 99px; background: #2f2b1c; }
u::after { content: ""; position: absolute; top: 5px; left: 5px; width: 22px; height: 22px; border-radius: 50%; background: #fff; }
u.on { background: #f9c106; } u.on::after { left: 25px; background: #12110a; }
</style>${body}`;

const work = mkdtempSync(join(tmpdir(), "eden-art-"));
writeFileSync(join(work, "art.html"), page);
for (const scale of [100, 125, 150, 200]) {
  execFileSync(browser, ["--headless=new", "--disable-sync", "--disable-extensions", "--no-first-run", "--no-default-browser-check", `--user-data-dir=${join(work, "profile")}`, "--hide-scrollbars", `--force-device-scale-factor=${scale / 100}`, `--window-size=${WIDE},${y + 4}`, `--screenshot=${join(here, `sheet-${scale}.png`)}`, pathToFileURL(join(work, "art.html")).href], { stdio: "ignore" });
}
writeFileSync(join(here, "places.json"), JSON.stringify(places) + "\n");
rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
