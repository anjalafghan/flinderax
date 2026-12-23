import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { keptId, putKeepsake } from "./db";
import { expect } from "./fixtures";

/** Two frames of a moment and eight of a turn, each its own flat colour, drawn by the browser itself. */
const COLOURS = ["#ff0000", "#00ff00", "#000000", "#202020", "#404040", "#606060", "#808080", "#a0a0a0", "#c0c0c0", "#e0e0e0"];

/** Marks a day that never was a slip ("An evening walk", 2 Jan 2026) and puts a 3D keepsake on it. */
export async function aDateWithAKeepsake(page: Page, name: string) {
  const res = await page.request.post("/api/dates/history/custom", { headers: { "X-Joy": "1" }, data: { title: "An evening walk", place: "", setting: "local", on: "2026-01-02", cost: "" } });
  expect(res.ok(), await res.text()).toBe(true);
  const frames = await page.evaluate(async (colours) => {
    const c = document.createElement("canvas");
    [c.width, c.height] = [60, 40];
    const g = c.getContext("2d")!;
    const out: number[][] = [];
    for (const colour of colours) {
      g.fillStyle = colour;
      g.fillRect(0, 0, 60, 40);
      const b = await new Promise<Blob>((r) => c.toBlob((x) => r(x!), "image/webp", 1));
      out.push([...new Uint8Array(await b.arrayBuffer())]);
    }
    return out;
  }, COLOURS);
  const from = mkdtempSync(join(tmpdir(), "joy-made-"));
  try {
    const bytes = frames.map((f) => Buffer.from(f));
    const head = Buffer.alloc(8 + bytes.length * 8);
    head.write("KSP1");
    head.writeUInt32LE(bytes.length, 4);
    bytes.forEach((b, i) => {
      head.writeUInt32LE(i, 8 + i * 8);
      head.writeUInt32LE(b.length, 12 + i * 8);
    });
    writeFileSync(join(from, "frames.pack"), Buffer.concat([head, ...bytes]));
    writeFileSync(join(from, "still.webp"), bytes[0]!);
    writeFileSync(join(from, "meta.json"), JSON.stringify({ name: "A donut on a stand", open: "One more thing", close: "Save the donut", width: 60, height: 40, moment: 2, turn: 8 }));
    putKeepsake(keptId(name), from);
  } finally {
    rmSync(from, { recursive: true });
  }
}
