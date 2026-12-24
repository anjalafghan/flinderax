import { describe, expect, test } from "bun:test";
import { away, held, indexOf, placeOf, settleOn } from "./place";

describe("the card carousel's places", () => {
  test("three cards go round: one in front, one each side, whichever is in front", () => {
    for (const pos of [0, 1, 2, 3, -1, 7]) expect([0, 1, 2].map((i) => away(i, pos, 3)).sort((a, b) => a - b)).toEqual([-1, 0, 1]);
  });
  test("a card changes sides only when it can't be seen", () => {
    expect(placeOf(0, 1.499, 3).opacity).toBeLessThan(0.01);
    expect(placeOf(0, 1.501, 3).opacity).toBeLessThan(0.01);
  });
  test("two cards don't go round, and the ends only give a little", () => {
    expect(away(1, 0, 2)).toBe(1);
    expect(away(0, 1, 2)).toBe(-1);
    expect(held(-1, 2)).toBe(-0.25);
    expect(held(2, 2)).toBe(1.25);
    expect(settleOn(1.4, 5, 1, 2)).toBe(1);
  });
  test("the front card faces you, whole, with the light off its edge", () => {
    const p = placeOf(2, 2, 3);
    expect(p.transform).toBe("translate3d(0.000%, 0, 0.00px) rotateY(0.000deg)");
    expect([p.opacity, p.glint]).toEqual([1, -1.3]);
  });
  test("the card nearest the front is on top, half way between two as well", () => {
    for (const pos of [0, 0.3, 0.7, 1]) {
      const by = [0, 1, 2].map((i) => ({ far: Math.abs(away(i, pos, 3)), layer: placeOf(i, pos, 3).layer })).sort((a, b) => a.far - b.far);
      expect(by[0]!.layer).toBeGreaterThan(by[1]!.layer);
    }
  });
  test("a flick moves one card, never two", () => {
    expect(settleOn(0.2, 9, 0, 3)).toBe(1);
    expect(settleOn(0.2, 0, 0, 3)).toBe(0);
    expect(settleOn(-1.9, -9, 0, 3)).toBe(-1);
    expect(indexOf(-1, 3)).toBe(2);
  });
});
