import { expect, test } from "bun:test";

import { JAR, MOST, fill, sizeFor, toss, tumble, type Bit } from "./tumble";

const seeded = (s = 7) => () => (s = (s * 16807) % 2147483647) / 2147483647;
const settle = (bits: Bit[], most = 1200) => {
  let n = 0;
  while (tumble(bits, 1 / 60) && n < most) n++;
  return n;
};
const inside = (b: Bit) => b.x - b.r >= JAR.left - 0.01 && b.x + b.r <= JAR.right + 0.01 && b.y + b.r <= JAR.floor + 0.01 && b.y - b.r >= JAR.neckTop - 0.01;

test("every paper falls in, comes to rest and stays in the glass, for a new year and a full one", () => {
  for (const n of [1, 11, 40, 200]) {
    const bits = fill(n, seeded());
    expect(bits.length).toBe(Math.min(n, MOST));
    expect(settle(bits)).toBeLessThan(1200);
    expect(bits.every(inside)).toBe(true);
    // It has fallen: nothing is left hanging in the neck.
    expect(Math.min(...bits.map((b) => b.y))).toBeGreaterThan(JAR.shoulder - 20);
  }
});

test("they pile up instead of lying in one another", () => {
  const bits = fill(11, seeded(3));
  settle(bits);
  for (const [i, a] of bits.entries())
    for (const b of bits.slice(i + 1)) expect(Math.hypot(a.x - b.x, a.y - b.y)).toBeGreaterThan((a.r + b.r) * 0.8);
});

test("a shake throws them up, and they settle again inside", () => {
  const bits = fill(11, seeded(5));
  settle(bits);
  const low = Math.min(...bits.map((b) => b.y));
  toss(bits, seeded(9));
  let high = low;
  for (let i = 0; i < 40; i++) {
    tumble(bits, 1 / 60);
    high = Math.min(high, ...bits.map((b) => b.y));
    expect(bits.every(inside)).toBe(true);
  }
  expect(high).toBeLessThan(low - 20);
  expect(settle(bits)).toBeLessThan(1200);
});

test("the more dates, the smaller each paper, never too small to see", () => {
  expect(sizeFor(5)).toBeGreaterThan(sizeFor(40));
  expect(sizeFor(5000)).toBe(6.5);
});
