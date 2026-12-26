// Plays the finished pictures of a 3D object (a keepsake, a bank card): its moment, then a turn a finger can lead.
// Frames are fetched when it is first played, and drawn only while something moves.
import { useCallback, useEffect, useRef, useState } from "react";
import { Pack } from "./pack";

/** What the player needs to know of an object. */
export type Frames = { pack: string; moment: number; turn: number };

const MOMENT_FPS = 15;
const TURN_FPS = 14;
const SLOW_MS = 1800;
/** Draws a keepsake's frames: `at` counts through the moment (0 … moment-1), `turn` round it (any number). */
class Player {
  private pack: Pack | null = null;
  private raf = 0;
  private want = -1;
  private drawn = -1;
  private run = 0;
  at = 0;
  turn = 0;
  private made: Frames;
  private canvas: HTMLCanvasElement;
  private onDraw: (on: boolean) => void;

  constructor(made: Frames, canvas: HTMLCanvasElement, onDraw: (on: boolean) => void) {
    this.made = made;
    this.canvas = canvas;
    this.onDraw = onDraw;
  }

  private frames() {
    if (this.pack?.failed) {
      this.pack.drop();
      this.pack = null;
    }
    return (this.pack ??= new Pack(this.made.pack));
  }

  /** Puts the frame for where it is now on the canvas (the nearest one that has arrived). */
  private show() {
    const { moment, turn } = this.made;
    const p = this.pack;
    if (!p) return;
    const settled = this.at >= moment - 1;
    const f = settled ? p.nearest(moment + (((Math.round(this.turn) % turn) + turn) % turn), moment, moment + turn, true) : null;
    const frame = f ?? p.nearest(Math.round(this.at), 0, moment);
    if (frame === null || frame === this.want) return;
    this.want = frame;
    void p.picture(frame).then((pic) => {
      // A newer frame may have been asked for while this one was unpacked.
      if (!pic || this.want !== frame || this.drawn === frame) return;
      const c = this.canvas;
      if (c.width !== pic.width || c.height !== pic.height) [c.width, c.height] = [pic.width, pic.height];
      const g = c.getContext("2d");
      if (!g) return;
      g.clearRect(0, 0, c.width, c.height);
      try {
        g.drawImage(pic, 0, 0);
      } catch {
        return; // let go of while it waited
      }
      this.drawn = frame;
      this.onDraw(true);
    });
  }

  /** Calls `step` with the seconds since the last picture until it answers false. */
  private loop(step: (dt: number) => boolean): Promise<void> {
    cancelAnimationFrame(this.raf);
    const run = ++this.run;
    return new Promise((done) => {
      let last = performance.now();
      const tick = (now: number) => {
        if (run !== this.run) return done();
        const dt = Math.min(0.1, (now - last) / 1000);
        last = now;
        const more = step(dt);
        this.show();
        if (more) this.raf = requestAnimationFrame(tick);
        else done();
      };
      this.raf = requestAnimationFrame(tick);
    });
  }

  /** Its moment; then, on show, one slow turn. False when the frames could not be had. */
  async play(round: boolean): Promise<boolean> {
    const run = ++this.run;
    const p = this.frames();
    // Half its moment is plenty to start on; on a slow line, a few frames spread through it will do.
    await Promise.race([p.ready(Math.ceil(this.made.moment / 2)), new Promise((r) => setTimeout(r, SLOW_MS)).then(() => p.ready(4))]);
    if (run !== this.run) return true;
    if (!p.got) return false;
    const end = this.made.moment - 1;
    await this.loop((dt) => (this.at = Math.min(end, this.at + dt * MOMENT_FPS)) < end);
    if (round && this.run === run + 1) await this.round();
    return true;
  }

  private async round() {
    const { moment, turn } = this.made;
    const run = this.run;
    await this.pack?.ready(moment + turn / 2);
    if (run !== this.run) return;
    const from = this.turn;
    await this.loop((dt) => {
      this.turn = Math.min(from + turn, this.turn + dt * TURN_FPS);
      return this.turn < from + turn;
    });
  }

  /** Back to the front by the short way, then its moment backwards. */
  async rewind() {
    const n = this.made.turn;
    const home = Math.round(this.turn / n) * n;
    await this.loop((dt) => {
      const step = dt * TURN_FPS * 2.2;
      this.turn = Math.abs(home - this.turn) <= step ? home : this.turn + Math.sign(home - this.turn) * step;
      if (this.turn !== home) return true;
      this.turn = 0;
      this.at = Math.max(0, this.at - dt * MOMENT_FPS * 1.5);
      return this.at > 0;
    });
    if (this.at === 0) {
      this.want = this.drawn = -1;
      this.onDraw(false);
    }
  }

  hold() {
    this.run += 1;
    cancelAnimationFrame(this.raf);
  }

  turnTo(turn: number) {
    this.at = this.made.moment - 1;
    this.turn = turn;
    this.show();
  }

  /** Let go of while moving: it runs on and slows down. */
  fling(speed: number) {
    let v = Math.max(-90, Math.min(90, speed));
    void this.loop((dt) => {
      this.turn += v * dt;
      v *= Math.exp(-3.2 * dt);
      return Math.abs(v) > 2;
    });
  }

  /** Let go of: it comes to rest on the nearest of its faces, `faces` to a turn, counting how fast it was going. */
  rest(speed: number, faces: number) {
    const step = this.made.turn / faces;
    let v = Math.max(-90, Math.min(90, speed));
    const home = Math.round((this.turn + v * 0.22) / step) * step;
    void this.loop((dt) => {
      // Small steps, so a slow phone's long frames can't make the spring overshoot.
      for (let left = dt; left > 0; left -= 0.016) {
        const h = Math.min(0.016, left);
        v += (60 * (home - this.turn) - 14 * v) * h;
        this.turn += v * h;
      }
      if (Math.abs(home - this.turn) > 0.05 || Math.abs(v) > 0.5) return true;
      this.turn = home;
      return false;
    });
  }

  drop() {
    this.hold();
    this.pack?.drop();
    this.pack = null;
  }
}

/** The picture and its player. `play` starts its moment and `round` adds the turn; leaving the screen stops it. */
export function useMade(made: Frames, play: boolean, round: boolean) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const player = useRef<Player | null>(null);
  const [live, setLive] = useState(false);
  const [busy, setBusy] = useState(false);
  const make = useCallback(() => {
    if (!player.current && canvas.current) player.current = new Player(made, canvas.current, setLive);
    return player.current;
  }, [made]);
  useEffect(
    () => () => {
      player.current?.drop();
      player.current = null;
      setLive(false);
    },
    [made],
  );
  useEffect(() => {
    if (!play) return void player.current?.rewind();
    const p = make();
    if (!p) return;
    let on = true;
    const slow = setTimeout(() => on && p.at === 0 && setBusy(true), 350);
    void p.play(round).finally(() => {
      clearTimeout(slow);
      if (on) setBusy(false);
    });
    // Frames started: nothing to wait for any more.
    const seen = setInterval(() => p.at > 0 && (setBusy(false), clearInterval(seen)), 200);
    return () => {
      on = false;
      clearTimeout(slow);
      clearInterval(seen);
      setBusy(false);
    };
  }, [play, round, make]);
  // Out of sight, it stops, and what it unpacked goes.
  useEffect(() => {
    const el = canvas.current;
    if (!el || typeof IntersectionObserver !== "function") return;
    const io = new IntersectionObserver((all) => !all[all.length - 1]!.isIntersecting && player.current?.hold());
    io.observe(el);
    return () => io.disconnect();
  }, []);
  return { canvas, player, live, busy, make };
}
