// The music box of the year page: off until someone turns it on, and only ever heard while the page is open
// and in front. Browsers let a page make a sound only after a touch, so a box left on starts at the first one.
import { jar as jarSound, page as pageSound, play, roomIn, secondsOf, type Room } from "./sounds";
import { BARS, BEATS, type Note } from "./tune";

const KEPT = "joy.year.music";
/** Notes are handed over this far ahead (s), and looked at this often (ms). */
const AHEAD = 1.2;
const LOOK_MS = 300;
const LOUD = 1.5;
/** A breath between one time through and the next, in beats. */
const REST = 3;

let ctx: AudioContext | null = null;
let room: Room | null = null;
let clock: ReturnType<typeof setInterval> | undefined;
let tune: Note[] = [];
let began = 0;
let nth = 0;

export const canPlay = () => typeof AudioContext === "function";

/** Left on last time. */
export function leftOn(): boolean {
  try {
    return localStorage.getItem(KEPT) === "1";
  } catch {
    return false;
  }
}
export function keep(on: boolean): void {
  try {
    if (on) localStorage.setItem(KEPT, "1");
    else localStorage.removeItem(KEPT);
  } catch {
    // Nowhere to keep it: it is simply off next time.
  }
}

function hand() {
  if (!ctx || !room) return;
  const length = secondsOf(BARS * BEATS + REST);
  for (;;) {
    const n = tune[nth % tune.length]!;
    const at = began + Math.floor(nth / tune.length) * length + secondsOf(n.at);
    if (at > ctx.currentTime + AHEAD) return;
    // Late (the page was asleep): skip it rather than play a handful at once.
    if (at >= ctx.currentTime) play(ctx, room.in, n, at);
    nth++;
  }
}

/** Starts it from the top. Must be called from a touch or a key. */
export function start(notes: Note[]): void {
  if (!canPlay() || notes.length === 0) return;
  stop();
  const c = new AudioContext();
  ctx = c;
  room = roomIn(c);
  room.out.connect(c.destination);
  room.out.gain.setValueAtTime(0.0001, c.currentTime);
  room.out.gain.exponentialRampToValueAtTime(LOUD, c.currentTime + 1.2);
  void c.resume();
  tune = notes;
  nth = 0;
  began = c.currentTime + 0.25;
  hand();
  clock = setInterval(hand, LOOK_MS);
}

/** Lets it die away. */
export function stop(): void {
  clearInterval(clock);
  const c = ctx;
  const r = room;
  ctx = null;
  room = null;
  if (!c || !r) return;
  r.out.gain.cancelScheduledValues(c.currentTime);
  r.out.gain.setTargetAtTime(0, c.currentTime, 0.18);
  setTimeout(() => void c.close().catch(() => {}), 900);
}

/** Another app or tab in front: it holds its breath, and goes on from the same note after. */
export function hush(quiet: boolean): void {
  if (!ctx) return;
  void (quiet ? ctx.suspend() : ctx.resume()).catch(() => {});
}

/** A page turned, the jar shaken: heard only while the box is on. */
export const pageTurned = () => ctx && room && pageSound(ctx, room.in, ctx.currentTime + 0.01);
export const jarShaken = () => ctx && room && jarSound(ctx, room.in, ctx.currentTime + 0.01);
