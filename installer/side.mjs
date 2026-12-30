// Draws the picture beside the first and last page of Setup: Eden's orb over a
// dark, warm ground. Setup only takes BMP files, so it is made at build time.
const W = 328, H = 628; // twice the size at 100 % scaling, for sharp screens

const mix = (a, b, t) => a.map((c, i) => c + (b[i] - c) * Math.min(1, Math.max(0, t)));
// The same gold as in ui/src/Orb.svelte.
const stops = [[0, [255, 238, 184]], [0.42, [230, 182, 74]], [0.82, [168, 116, 22]], [1, [138, 91, 12]]];
function gold(t) {
  const next = Math.max(1, stops.findIndex(([at]) => at >= t));
  const [from, a] = stops[next - 1], [to, b] = stops[next];
  return mix(a, b, (t - from) / (to - from));
}

function pixel(x, y) {
  const [cx, cy, r] = [W / 2, H * 0.4, 74];
  const d = Math.hypot(x - cx, y - cy);
  let color = mix([42, 37, 27], [26, 24, 18], y / H);
  color = mix(color, [224, 180, 74], 0.42 * Math.exp(-Math.max(0, d - r) / 46));
  const light = Math.hypot(x - (cx - r * 0.34), y - (cy - r * 0.44)) / (r * 1.55);
  return mix(color, gold(Math.min(1, light)), r + 0.5 - d);
}

/** A 24-bit BMP. */
export function side() {
  const row = Math.ceil((W * 3) / 4) * 4, bmp = Buffer.alloc(54 + row * H);
  bmp.write("BM");
  bmp.writeUInt32LE(bmp.length, 2);
  bmp.writeUInt32LE(54, 10);
  bmp.writeUInt32LE(40, 14);
  bmp.writeInt32LE(W, 18);
  bmp.writeInt32LE(H, 22);
  bmp.writeUInt16LE(1, 26);
  bmp.writeUInt16LE(24, 28);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const [red, green, blue] = pixel(x, y);
      // A little noise hides the steps in the dark gradient.
      const noise = Math.random() - 0.5;
      const at = 54 + (H - 1 - y) * row + x * 3;
      [blue, green, red].forEach((c, i) => (bmp[at + i] = Math.min(255, Math.max(0, Math.round(c + noise)))));
    }
  }
  return bmp;
}
