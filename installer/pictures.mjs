// Cuts the sheets in installer/art into BMP files, the only kind Setup takes.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { inflateSync } from "node:zlib";

const art = join(dirname(fileURLToPath(import.meta.url)), "art");

/** Reads an 8-bit PNG without interlacing, as browsers write it. */
function png(file) {
  const data = readFileSync(file);
  const [width, height, kind] = [data.readUInt32BE(16), data.readUInt32BE(20), data[25]];
  const bytes = { 2: 3, 6: 4 }[kind];
  if (!bytes || data[24] !== 8 || data[28] !== 0) throw new Error(`${file}: another kind of PNG`);
  const parts = [];
  for (let at = 8; at < data.length; ) {
    const size = data.readUInt32BE(at);
    if (data.toString("latin1", at + 4, at + 8) === "IDAT") parts.push(data.subarray(at + 8, at + 8 + size));
    at += size + 12;
  }
  const raw = inflateSync(Buffer.concat(parts)), row = width * bytes, out = Buffer.alloc(row * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (row + 1)];
    for (let x = 0; x < row; x++) {
      const left = x < bytes ? 0 : out[y * row + x - bytes];
      const up = y ? out[(y - 1) * row + x] : 0;
      const corner = y && x >= bytes ? out[(y - 1) * row + x - bytes] : 0;
      const [a, b, c] = [Math.abs(up - corner), Math.abs(left - corner), Math.abs(left + up - 2 * corner)];
      const guess = [0, left, up, (left + up) >> 1, a <= b && a <= c ? left : b <= c ? up : corner][filter];
      out[y * row + x] = raw[y * (row + 1) + 1 + x] + guess;
    }
  }
  return { width, height, bytes, pixels: out };
}

/** A 24-bit BMP of a part of a picture. */
function bmp({ width, height, bytes, pixels }, top, wide, high) {
  if (wide > width || top + high > height) throw new Error("the sheet is too small");
  const row = Math.ceil((wide * 3) / 4) * 4, out = Buffer.alloc(54 + row * high);
  out.write("BM");
  out.writeUInt32LE(out.length, 2);
  out.writeUInt32LE(54, 10);
  out.writeUInt32LE(40, 14);
  out.writeInt32LE(wide, 18);
  out.writeInt32LE(high, 22);
  out.writeUInt16LE(1, 26);
  out.writeUInt16LE(24, 28);
  for (let y = 0; y < high; y++) {
    for (let x = 0; x < wide; x++) {
      const from = ((top + y) * width + x) * bytes, to = 54 + (high - 1 - y) * row + x * 3;
      for (let i = 0; i < 3; i++) out[to + i] = pixels[from + 2 - i];
    }
  }
  return out;
}

/** Writes folders 100, 125, 150 and 200, and `sizes.nsh` with the widths. */
export function pictures(folder) {
  const places = JSON.parse(readFileSync(join(art, "places.json"), "utf8"));
  for (const scale of [100, 125, 150, 200]) {
    const sheet = png(join(art, `sheet-${scale}.png`));
    mkdirSync(join(folder, `${scale}`), { recursive: true });
    const at = (n) => Math.round((n * scale) / 100);
    for (const [name, [top, wide, high]] of Object.entries(places)) {
      writeFileSync(join(folder, `${scale}`, `${name}.bmp`), bmp(sheet, at(top), at(wide), at(high)));
    }
  }
  writeFileSync(join(folder, "sizes.nsh"), Object.entries(places).map(([n, [, wide]]) => `!define WIDTH_${n} ${wide}\n`).join(""));
}
