// The colours of the window. Buttons are yellow in every look; what changes is
// what they lie on.

export type Mode = "system" | "light" | "dark";
export type Base = { look: string; name: string; about: string };

export const bases: Record<"light" | "dark", Base[]> = {
  light: [
    { look: "eden", name: "Eden", about: "White" },
    { look: "gray", name: "Gray", about: "Soft gray" },
    { look: "yellow", name: "Yellow", about: "Warm sand" },
  ],
  dark: [
    { look: "eden", name: "Eden", about: "Night" },
    { look: "gray", name: "Gray", about: "Lighter than night" },
    { look: "yellow", name: "Yellow", about: "Deep honey" },
    { look: "black", name: "Black", about: "The darkest" },
  ],
};

export type Looks = { mode: Mode; light: string; dark: string; side: "dark" | "same" };

const windows = matchMedia("(prefers-color-scheme: dark)");

export function read(): Looks {
  const get = (key: string) => localStorage.getItem(key) ?? "";
  const known = (of: "light" | "dark") => bases[of].find((b) => b.look === get(`look-${of}`))?.look ?? "eden";
  const mode = get("theme");
  return { mode: mode === "light" || mode === "dark" ? mode : "system", light: known("light"), dark: known("dark"), side: get("side") === "same" ? "same" : "dark" };
}

/** Is the window dark with these? */
export const isDark = (looks: Looks) => (looks.mode === "system" ? windows.matches : looks.mode === "dark");

/** Draws the window in this look. Returns the colour behind the menu, for the title bar. */
export function draw(looks: Looks) {
  const dark = isDark(looks);
  const root = document.documentElement;
  Object.assign(root.dataset, { theme: dark ? "dark" : "light", look: dark ? looks.dark : looks.light, side: looks.side });
  const night = dark || looks.side === "dark";
  const color = getComputedStyle(root).getPropertyValue(night ? "--dark-bg" : "--light-bg").trim();
  return { color, dark: night };
}

export function keep(looks: Looks) {
  localStorage.setItem("theme", looks.mode);
  localStorage.setItem("look-light", looks.light);
  localStorage.setItem("look-dark", looks.dark);
  localStorage.setItem("side", looks.side);
}

/** Calls back when Windows changes between light and dark. */
export const follow = (changed: () => void) => windows.addEventListener("change", changed);
