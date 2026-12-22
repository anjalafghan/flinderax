import { expect, test } from "bun:test";

import { BULBS, nails, wireAt, wirePath } from "./wire";

test("the wire is in one piece from edge to edge, and stays in its space", () => {
  let last = wireAt(0);
  for (let x = 0; x <= 1.0001; x += 0.005) {
    const y = wireAt(x);
    expect(Math.abs(y - last)).toBeLessThan(0.05);
    expect(y).toBeGreaterThanOrEqual(0);
    expect(y).toBeLessThan(0.9);
    last = y;
  }
  expect(wirePath.startsWith("M-20.0,")).toBe(true);
});

test("it hangs lower between the nails than at them, and every bulb is on it", () => {
  for (const n of nails) {
    expect(wireAt(n.x)).toBeCloseTo(n.y, 6);
    expect(wireAt(n.x + 0.1)).toBeGreaterThan(n.y);
    expect(wireAt(n.x - 0.1)).toBeGreaterThan(n.y);
  }
  for (const b of BULBS) expect(b.y).toBe(wireAt(b.x));
});
