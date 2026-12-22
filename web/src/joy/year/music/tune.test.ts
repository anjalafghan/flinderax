import { expect, test } from "bun:test";

import { BARS, BEATS, CHORDS, keyOf, tuneOf } from "./tune";

const dates = (n: number) => Array.from({ length: n }, (_, i) => ({ slip_key: `date ${i}`, day: `${i + 1} Nov` }));
const SCALE = new Set([2, 4, 6, 7, 9, 11, 1]);
const tune = (n: number) => tuneOf(dates(n)).filter((x) => x.hand === "tune");

test("the same year plays the same tune, and one more date changes it", () => {
  expect(tuneOf(dates(11))).toEqual(tuneOf(dates(11)));
  expect(tuneOf(dates(11))).not.toEqual(tuneOf(dates(12)));
});

test("every note is in D, for a new year, a short one and a full one", () => {
  for (const n of [0, 1, 3, 11, 60]) for (const x of tuneOf(dates(n))) expect(SCALE.has(x.key % 12)).toBe(true);
});

test("each bar starts on its chord, fills its three beats, and the tune never leaps past an octave", () => {
  for (const n of [0, 1, 11, 60]) {
    const notes = tune(n);
    for (let b = 0; b < BARS; b++) {
      const bar = notes.filter((x) => x.at >= b * BEATS && x.at < (b + 1) * BEATS);
      expect(bar.reduce((s, x) => s + x.long, 0)).toBe(BEATS);
      const chord = [0, 2, 4].map((k) => keyOf(CHORDS[b]! + k) % 12);
      expect(chord).toContain(bar[0]!.key % 12);
    }
    notes.slice(1).forEach((x, i) => expect(Math.abs(x.key - notes[i]!.key)).toBeLessThanOrEqual(12));
  }
});

test("it comes home to D at the end, so it can start again", () => {
  for (const n of [0, 5, 11, 40]) expect(tune(n).at(-1)!.key % 12).toBe(2);
});
