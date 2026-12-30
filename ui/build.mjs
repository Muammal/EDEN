// Builds the window into app/ui, which is what gets compiled into Eden.
//
//     node ui/build.mjs
//
// The packages live in EdenData, because thousands of small files would
// otherwise be synced by OneDrive.
import { execSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const store = join(process.env.EDEN_DATA ?? join(homedir(), "EdenData"), "ui-packages");
const packages = join(store, "node_modules");

mkdirSync(store, { recursive: true });
const same = (name) =>
  existsSync(join(here, name)) === existsSync(join(store, name)) &&
  (!existsSync(join(here, name)) ||
    readFileSync(join(here, name), "utf8") === readFileSync(join(store, name), "utf8"));
if (!existsSync(packages) || !same("package.json") || !same("package-lock.json")) {
  for (const name of ["package.json", "package-lock.json"]) {
    if (existsSync(join(here, name))) copyFileSync(join(here, name), join(store, name));
  }
  execSync("npm install --no-audit --no-fund", { cwd: store, stdio: "inherit" });
  copyFileSync(join(store, "package-lock.json"), join(here, "package-lock.json"));
  copyFileSync(join(store, "package.json"), join(here, "package.json"));
}

const load = (path) => import(pathToFileURL(join(packages, path)).href);
const { build } = await load("vite/dist/node/index.js");
const { svelte, vitePreprocess } = await load("@sveltejs/vite-plugin-svelte/src/index.js");

// Source files sit outside the package folder, so bare imports need directions.
const find = {
  name: "eden-packages",
  enforce: "pre",
  resolveId(id, importer) {
    if (/^[.\/\0]|^[a-z]:|^virtual:/i.test(id) || importer?.includes("node_modules")) return null;
    return this.resolve(id, join(store, "index.js"), { skipSelf: true });
  },
};

await build({
  configFile: false,
  root: here,
  base: "./",
  logLevel: "warn",
  // Style sheets are resolved separately from scripts.
  resolve: { alias: { "@fontsource-variable": join(packages, "@fontsource-variable") } },
  plugins: [find, svelte({ configFile: false, preprocess: vitePreprocess() })],
  build: {
    outDir: join(here, "../app/ui"),
    emptyOutDir: true,
    target: "chrome120",
    modulePreload: false,
    assetsInlineLimit: 0,
    rollupOptions: {
      output: {
        entryFileNames: "[name].js",
        chunkFileNames: "[name].js",
        assetFileNames: "[name][extname]",
      },
    },
  },
});
