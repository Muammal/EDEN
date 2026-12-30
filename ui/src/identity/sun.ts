// How the sun moves, taken from the identity's components/eden-ui.js. The same
// numbers are in app/src/sun.rs, for the sun outside this window.
//
// One ray is 16 units wide on a box of 240. The disc has a radius of 3 rays and
// a gap of 1, and the ten rays stand 36 degrees apart.

export type SunState = "idle" | "listening" | "thinking" | "working" | "answering" | "waiting";
export type Ray = { len: number; op: number };

export const RAYS = 10;
export const WIDTH = 16;
export const START = 64;

/** Where a ray wants to be at the time `t`, in seconds. */
export function ray(state: SunState, i: number, t: number, level: number, progress: number): Ray {
  switch (state) {
    case "idle":
      return { len: 24 + 3 * Math.sin(t * 1.5), op: 1 };
    case "listening":
      return { len: 22 + 32 * level * Math.abs(Math.sin(t * 3.1 + i * 2.4) * Math.cos(t * 1.7 + i * 1.3)), op: 1 };
    case "thinking": {
      const behind = (((t * 7 - i) % RAYS) + RAYS) % RAYS;
      return { len: 40, op: Math.max(0.14, 1 - behind * 0.13) };
    }
    case "working":
      return { len: 40, op: Math.min(1, Math.max(0.18, progress * RAYS - i)) };
    case "answering":
      return { len: 47 + 3 * Math.sin(t * 2.6), op: 1 };
    case "waiting":
      return { len: 16, op: 1 };
  }
}

/** The pose of each state when Windows is set to show no animations. */
export function pose(state: SunState, i: number, progress: number): Ray {
  if (state === "idle") return { len: 24, op: 1 };
  if (state === "listening") return { len: [26, 44, 32, 54, 28, 40, 24, 50, 34, 46][i], op: 1 };
  if (state === "thinking") return { len: 40, op: [1, 0.82, 0.66, 0.52, 0.4, 0.3, 0.22, 0.16, 0.14, 0.14][i] };
  if (state === "answering") return { len: 50, op: 1 };
  return ray(state, i, 0, 0, progress);
}

export const disc = (state: SunState) => (state === "waiting" ? 36 : state === "answering" ? 54 : 48);

/** Both ends of a ray's centre line. */
export function line(i: number, len: number) {
  const a = ((-90 + 36 * i) * Math.PI) / 180;
  const from = START + WIDTH / 2;
  const to = START + Math.max(len, WIDTH + 0.01) - WIDTH / 2;
  return { x1: 120 + from * Math.cos(a), y1: 120 + from * Math.sin(a), x2: 120 + to * Math.cos(a), y2: 120 + to * Math.sin(a) };
}
