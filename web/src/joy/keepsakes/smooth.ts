// Nothing plays while the phone is busy: a keepsake's moment waits until frames are coming steadily and
// scrolling has stopped, and moments that start by themselves take turns.
import { useEffect, useState } from "react";

const STEADY_FRAMES = 9;
const STEADY_MS = 30;
/** A slow phone still gets its moment, a little late. */
const MOST_MS = 2600;

/** Calls `run` once the page is steady. Returns a cancel. */
export function whenSmooth(run: () => void): () => void {
  if (typeof requestAnimationFrame !== "function") return () => {};
  const started = performance.now();
  let last = started;
  let steady = 0;
  let moved = false;
  const onScroll = () => (moved = true);
  // Capture hears the gallery's own scroller too.
  window.addEventListener("scroll", onScroll, { capture: true, passive: true });
  const stop = () => {
    cancelAnimationFrame(raf);
    window.removeEventListener("scroll", onScroll, true);
  };
  const frame = (now: number) => {
    steady = now - last < STEADY_MS && !moved ? steady + 1 : 0;
    last = now;
    const scrolling = moved;
    moved = false;
    if (steady >= STEADY_FRAMES || (now - started > MOST_MS && !scrolling)) {
      stop();
      run();
    } else raf = requestAnimationFrame(frame);
  };
  let raf = requestAnimationFrame(frame);
  return stop;
}

/** True once `on` has been true and the page steady; false as soon as `on` is. */
export function useCue(on: boolean): boolean {
  const [ready, setReady] = useState(false);
  if (!on && ready) setReady(false);
  useEffect(() => (on ? whenSmooth(() => setReady(true)) : undefined), [on]);
  return on && ready;
}

let line: Promise<unknown> = Promise.resolve();
/** One after another: `job` starts when the ones before it are done. */
export function takeTurn(job: () => Promise<unknown>): void {
  line = line.then(job, job);
}

const jobs: (() => void)[] = [];
let mounting = false;
function next() {
  const job = jobs.shift();
  if (!job) return void (mounting = false);
  job();
  // A frame to draw it, and one to answer a finger, before the next.
  requestAnimationFrame(() => requestAnimationFrame(next));
}
/** Puts drawings on the page one at a time instead of all in one long freeze. Returns a cancel. */
export function mountInTurn(job: () => void): () => void {
  jobs.push(job);
  if (!mounting) {
    mounting = true;
    requestAnimationFrame(next);
  }
  return () => {
    const i = jobs.indexOf(job);
    if (i >= 0) jobs.splice(i, 1);
  };
}
