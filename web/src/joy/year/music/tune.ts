// Our year as a tune for a music box. Pure: dates in, notes out. A slow waltz in D; every bar of the melody
// is one of our dates, so the same year always plays the same and another date changes it.
import type { YearDate } from "../api";
import { seedOf, steps } from "../book/scrap";

export interface Note {
  /** When, and for how long, in beats. */
  at: number;
  long: number;
  /** MIDI: 60 is middle C. */
  key: number;
  /** How hard, 0 to 1. */
  hard: number;
  hand: "tune" | "bass" | "chord";
}

export const BEATS = 3;
export const BPM = 88;

/** D major, from D up, in semitones. */
const SCALE = [0, 2, 4, 5, 7, 9, 11];
const D5 = 74;
/** The melody keeps between these steps of the scale, from D5: a music box has only so many teeth. */
const LOW = -3;
const HIGH = 9;

/** The key of a step of the scale: 0 is D5, 7 the D above it. */
export const keyOf = (step: number) => D5 + 12 * Math.floor(step / 7) + SCALE[((step % 7) + 7) % 7]!;

/** The chord of each bar, by the step it is built on. Eight bars that lead home, and eight that wander first. */
const HOME = [0, 5, 3, 4, 0, 5, 4, 0];
const AWAY = [3, 4, 2, 5, 3, 1, 4, 4];
/** Home, home again, away, and home. */
export const CHORDS = [...HOME, ...HOME, ...AWAY, ...HOME];
export const BARS = CHORDS.length;

/** How a bar of three goes, in beats. */
const RHYTHMS = [
  [2, 1],
  [1, 1, 1],
  [1.5, 0.5, 1],
  [1, 0.5, 0.5, 1],
];

const inChord = (step: number, chord: number) => [0, 2, 4].includes((((step - chord) % 7) + 7) % 7);

/** The note of the chord nearest to `near`, inside the box; `up` settles a tie. */
function onChord(near: number, chord: number, up: boolean): number {
  for (let d = 0; d < 7; d++)
    for (const step of up ? [near + d, near - d] : [near - d, near + d]) if (step >= LOW && step <= HIGH && inChord(step, chord)) return step;
  return 0;
}

/** One bar: it starts on the chord, near where the last one ended, and walks from there. */
function bar(name: string, chord: number, from: number, last: boolean): { steps: number[]; longs: number[]; end: number } {
  const next = steps(seedOf(name));
  // A phrase comes to rest on a long note.
  if (last) {
    const end = onChord(from, chord, false);
    return { steps: [end], longs: [3], end };
  }
  const longs = RHYTHMS[Math.floor(next() * RHYTHMS.length)]!;
  // High up it leans down and low down it leans up, so it never runs off the end of the comb.
  const lean = (from - 3) / 12;
  let at = onChord(from + (next() - 0.5 - lean > 0 ? 2 : -2), chord, next() > 0.5);
  const out = [at];
  for (let i = 1; i < longs.length; i++) {
    const way = next() - 0.5 - (at - 3) / 12 > 0 ? 1 : -1;
    at = Math.max(LOW, Math.min(HIGH, at + way * (next() < 0.75 ? 1 : 2)));
    out.push(at);
  }
  return { steps: out, longs, end: at };
}

/** The whole tune once through, in the order it is played. */
export function tuneOf(dates: Pick<YearDate, "slip_key" | "day">[]): Note[] {
  const names = dates.length ? dates.map((d) => `${d.slip_key} ${d.day}`) : ["the first page"];
  const out: Note[] = [];
  let from = 2;
  CHORDS.forEach((chord, b) => {
    const part = Math.floor(b / 8);
    // Home is the same every time it comes round; away starts where home left off in the year.
    const nth = part === 2 ? 8 + (b % 8) : b % 8;
    if (b % 8 === 0 && part !== 2) from = 2;
    const { steps: line, longs, end } = bar(`${names[nth % names.length]} ${Math.floor(nth / names.length)}`, chord, from, b % 8 === 7 || b % 8 === 3);
    from = end;
    let at = b * BEATS;
    line.forEach((step, i) => {
      const home = b % 8 === 7 && part !== 2;
      out.push({ at, long: longs[i]!, key: keyOf(home ? (from > 3 ? 7 : 0) : step), hard: i === 0 ? 0.8 : 0.58, hand: "tune" });
      at += longs[i]!;
    });
    // Underneath: a low note, then the chord twice, softly.
    const root = chord > 3 ? chord - 7 : chord;
    out.push({ at: b * BEATS, long: 3, key: keyOf(root) - 24, hard: 0.5, hand: "bass" });
    for (const beat of [1, 2]) for (const up of [2, 4]) out.push({ at: b * BEATS + beat, long: 1, key: keyOf(root + up) - 12, hard: 0.22, hand: "chord" });
  });
  return out.sort((a, b) => a.at - b.at);
}
