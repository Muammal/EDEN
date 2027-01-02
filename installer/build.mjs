// Builds EdenData/Eden-Setup.exe from the release build, the speech models and NOCA.
//
//     cargo build --release -p eden
//     node installer/build.mjs
//
// With --preview it builds Eden-Setup-Preview.exe in EdenData/target/installer,
// which shows all pages and installs nothing.
//
// Needs NSIS (nsis.sourceforge.io) in EdenData/setup/nsis, or the path of
// makensis.exe in MAKENSIS.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { pictures } from "./pictures.mjs";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const data = join(homedir(), "EdenData");
const nsis = join(data, "setup", "nsis");
const makensis = process.env.MAKENSIS ?? readdirSync(nsis).map((d) => join(nsis, d, "makensis.exe")).find(existsSync);
const noca = readdirSync(join(data, "noca")).find((d) => existsSync(join(data, "noca", d, "computer_controller.exe")));
const version = readFileSync(join(repo, "Cargo.toml"), "utf8").match(/^version = "(.+)"/m)[1];
const preview = process.argv.includes("--preview");
const target = process.env.CARGO_TARGET_DIR ?? join(data, "target");
const work = join(target, "installer");
const out = preview ? join(work, "Eden-Setup-Preview.exe") : join(data, "Eden-Setup.exe");

mkdirSync(work, { recursive: true });
pictures(work);

const defines = { ART: work, REPO: repo, DATA: data, NOCA: noca, VERSION: version, OUT: out, PROGRAM: join(target, "release", "eden.exe"), ...(preview && { PREVIEW: 1 }) };
execFileSync(makensis, ["/V2", "/INPUTCHARSET", "UTF8", ...Object.entries(defines).map(([k, v]) => `/D${k}=${v}`), join(repo, "installer", "eden.nsi")], { stdio: "inherit" });
console.log(`${out}, ${Math.round(statSync(out).size / 1e6)} MB`);
