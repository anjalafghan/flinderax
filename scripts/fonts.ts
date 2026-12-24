// Trims and packs the app's fonts: `bun scripts/fonts.ts <folder of ttf files>`.
// The ttf files are those of github.com/google/fonts (ofl/outfit, poppins, josefinsans, fredoka).
// Needs HarfBuzz's `hb-subset` (brew install harfbuzz). Run by hand when a font changes; the results are committed.
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { brotliCompressSync, constants } from "node:zlib";

/** Latin, and the marks joy writes: quotes, dashes, ₹, arrows, minus, a heart. */
const UNICODES = "20-7E,A0-FF,131,152-153,2010-2026,2032-2033,20B9,2190-2193,2212,2665";

const root = path.join(import.meta.dir, "..", "web", "src");
const FONTS: [from: string, to: string, axes?: string][] = [
  ["Outfit.ttf", "fonts/Outfit.woff2"],
  ["JosefinSans.ttf", "fonts/JosefinSans.woff2"],
  ["Poppins-Regular.ttf", "fonts/Poppins-400.woff2"],
  ["Poppins-Medium.ttf", "fonts/Poppins-500.woff2"],
  ["Poppins-SemiBold.ttf", "fonts/Poppins-600.woff2"],
  ["Fredoka.ttf", "joy/fonts/fredoka-latin.woff2", "wdth=100"],
];

/** WOFF2's variable-length number: 7 bits a byte, the high bit on all but the last. */
function base128(n: number): number[] {
  const out = [n & 0x7f];
  for (let rest = n >>> 7; rest > 0; rest >>>= 7) out.unshift((rest & 0x7f) | 0x80);
  return out;
}

/**
 * A TrueType font as WOFF2 (w3.org/TR/WOFF2), its tables as they are: glyf and loca carry transform
 * version 3 ("none"), and every tag is written out (known-table index 63). One Brotli stream.
 */
export function sfntToWoff2(sfnt: Uint8Array): Uint8Array {
  const view = new DataView(sfnt.buffer, sfnt.byteOffset, sfnt.byteLength);
  const count = view.getUint16(4);
  const tables = Array.from({ length: count }, (_, i) => {
    const at = 12 + i * 16;
    const tag = String.fromCharCode(...sfnt.subarray(at, at + 4));
    const offset = view.getUint32(at + 8);
    return { tag, data: sfnt.slice(offset, offset + view.getUint32(at + 12)) };
  });
  // loca comes straight after glyf.
  const loca = tables.findIndex((t) => t.tag === "loca");
  if (loca >= 0) {
    const [table] = tables.splice(loca, 1);
    tables.splice(tables.findIndex((t) => t.tag === "glyf") + 1, 0, table!);
  }
  // The head table says the font has been through a lossless change (flags, bit 11).
  const head = tables.find((t) => t.tag === "head");
  if (head) head.data[16]! |= 0x08;

  // The known index is required for glyf (10) and loca (11): decoders read their transform by it.
  const directory = tables.flatMap(({ tag, data }) => {
    const known = tag === "glyf" ? 10 : tag === "loca" ? 11 : null;
    const flag = known === null ? [63, ...new TextEncoder().encode(tag)] : [known | (3 << 6)];
    return [...flag, ...base128(data.length)];
  });
  const packed = brotliCompressSync(Buffer.concat(tables.map((t) => t.data)), {
    params: { [constants.BROTLI_PARAM_MODE]: constants.BROTLI_MODE_FONT, [constants.BROTLI_PARAM_QUALITY]: 11 },
  });
  const pad = (n: number) => (n + 3) & ~3;
  const size = pad(48 + directory.length + packed.length);
  const out = new Uint8Array(size);
  const o = new DataView(out.buffer);
  o.setUint32(0, 0x774f4632);
  o.setUint32(4, view.getUint32(0));
  o.setUint32(8, size);
  o.setUint16(12, count);
  o.setUint32(16, tables.reduce((sum, t) => sum + pad(t.data.length), 12 + count * 16));
  o.setUint32(20, packed.length);
  o.setUint16(24, 1);
  out.set(directory, 48);
  out.set(packed, 48 + directory.length);
  return out;
}

if (import.meta.main) {
  const from = process.argv[2];
  if (!from) throw new Error("Usage: bun scripts/fonts.ts <folder of ttf files>");
  const tmp = await mkdtemp(path.join(tmpdir(), "joy-fonts-"));
  try {
    for (const [ttf, to, axes] of FONTS) {
      const cut = path.join(tmp, ttf);
      const args = [path.join(from, ttf), `--unicodes=${UNICODES}`, "--layout-features=*", `--output-file=${cut}`];
      if (axes) args.push(`--variations=${axes}`);
      const run = Bun.spawnSync(["hb-subset", ...args], { stderr: "inherit" });
      if (!run.success) throw new Error(`hb-subset failed on ${ttf}`);
      const packed = sfntToWoff2(new Uint8Array(await readFile(cut)));
      await writeFile(path.join(root, to), packed);
      console.log(`${to} ${(packed.length / 1024).toFixed(1)} kB`);
    }
  } finally {
    await rm(tmp, { recursive: true, force: true });
  }
}
