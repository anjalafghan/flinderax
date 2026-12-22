// The sounds themselves, made on the spot from sine waves and noise: nothing is downloaded. Every one takes
// the context it is made in, so a tune can be rendered to be measured as well as played.
import { BPM, type Note } from "./tune";

const hz = (key: number) => 440 * 2 ** ((key - 69) / 12);

/** The room it is heard in: everything goes in at `dry`, and a little of it rings on. */
export interface Room {
  in: GainNode;
  out: GainNode;
}

export function roomIn(ctx: BaseAudioContext): Room {
  const inn = ctx.createGain();
  const out = ctx.createGain();
  // A soft room: two seconds of noise dying away, duller as it goes.
  const n = Math.floor(ctx.sampleRate * 2.2);
  const ring = ctx.createBuffer(2, n, ctx.sampleRate);
  for (let side = 0; side < 2; side++) {
    const d = ring.getChannelData(side);
    let low = 0;
    for (let i = 0; i < n; i++) {
      const t = i / n;
      const dull = 0.55 - 0.45 * t;
      low += ((Math.random() * 2 - 1) - low) * dull;
      d[i] = low * (1 - t) ** 3.2;
    }
  }
  const reverb = ctx.createConvolver();
  reverb.buffer = ring;
  const wet = ctx.createGain();
  wet.gain.value = 0.34;
  // Many notes at once never crackle.
  const hold = ctx.createDynamicsCompressor();
  hold.threshold.value = -16;
  hold.ratio.value = 4;
  hold.attack.value = 0.004;
  hold.release.value = 0.22;
  inn.connect(hold);
  inn.connect(reverb).connect(wet).connect(hold);
  hold.connect(out);
  return { in: inn, out };
}

/** One sine that starts at `at`, as loud as `loud`, and dies away over `ring` seconds. */
function ping(ctx: BaseAudioContext, to: AudioNode, f: number, at: number, loud: number, ring: number, attack = 0.002) {
  if (f > 15000) return;
  const o = ctx.createOscillator();
  const g = ctx.createGain();
  o.frequency.value = f;
  g.gain.setValueAtTime(0.0001, at);
  g.gain.exponentialRampToValueAtTime(loud, at + attack);
  g.gain.exponentialRampToValueAtTime(0.0001, at + attack + ring);
  o.connect(g).connect(to);
  o.start(at);
  o.stop(at + attack + ring + 0.02);
}

/** A tooth of the comb: the note, the bright ring of the steel over it, and the tick of the pin letting go. */
function tooth(ctx: BaseAudioContext, to: AudioNode, key: number, at: number, hard: number) {
  const f = hz(key);
  // Low teeth are long and ring on; high ones are short.
  const ring = Math.max(0.9, Math.min(3.4, 2.4 * (587 / f) ** 0.6));
  ping(ctx, to, f, at, 0.19 * hard, ring);
  ping(ctx, to, f * 2.003, at, 0.05 * hard, ring * 0.55);
  ping(ctx, to, f * 3.01, at, 0.016 * hard, ring * 0.3);
  ping(ctx, to, f * 6.27, at, 0.022 * hard, 0.09);
}

/** Plays one note of the tune at `at` seconds. */
export function play(ctx: BaseAudioContext, to: AudioNode, n: Note, at: number) {
  if (n.hand === "bass") {
    tooth(ctx, to, n.key, at, n.hard * 0.8);
    // A breath of warmth under each bar.
    ping(ctx, to, hz(n.key + 12), at, 0.03, 2.6, 0.5);
  } else tooth(ctx, to, n.key, at, n.hard);
}

export const secondsOf = (beats: number) => (beats * 60) / BPM;

let noise: AudioBuffer | null = null;
function hiss(ctx: BaseAudioContext): AudioBufferSourceNode {
  if (!noise || noise.sampleRate !== ctx.sampleRate) {
    noise = ctx.createBuffer(1, ctx.sampleRate, ctx.sampleRate);
    const d = noise.getChannelData(0);
    for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
  }
  const s = ctx.createBufferSource();
  s.buffer = noise;
  return s;
}

/** A page of paper going over: it lifts with a rustle, sweeps, and lands with a soft pat. */
export function page(ctx: BaseAudioContext, to: AudioNode, at: number) {
  for (const [late, long, from, till, loud] of [[0, 0.16, 5200, 3000, 0.11], [0.1, 0.42, 2400, 5600, 0.16], [0.5, 0.13, 1500, 500, 0.26]] as const) {
    const s = hiss(ctx);
    const band = ctx.createBiquadFilter();
    band.type = "bandpass";
    band.Q.value = 0.8;
    band.frequency.setValueAtTime(from, at + late);
    band.frequency.exponentialRampToValueAtTime(till, at + late + long);
    const g = ctx.createGain();
    g.gain.setValueAtTime(0.0001, at + late);
    g.gain.exponentialRampToValueAtTime(loud, at + late + long * 0.35);
    g.gain.exponentialRampToValueAtTime(0.0001, at + late + long);
    s.connect(band).connect(g).connect(to);
    s.start(at + late, Math.random() * 0.4);
    s.stop(at + late + long + 0.02);
  }
}

/** The jar shaken: papers patter on the glass, and it chimes. */
export function jar(ctx: BaseAudioContext, to: AudioNode, at: number) {
  // Notes of the tune's own chord, so it chimes with whatever is playing.
  const chimes = [86, 90, 93, 98, 102];
  for (let i = 0; i < 7; i++) {
    const f = hz(chimes[Math.floor(Math.random() * chimes.length)]!);
    const when = at + 0.02 + Math.random() * 0.55;
    const loud = 0.02 + Math.random() * 0.03;
    ping(ctx, to, f, when, loud, 0.7);
    ping(ctx, to, f * 2.76, when, loud * 0.4, 0.22);
  }
  for (let i = 0; i < 9; i++) {
    const s = hiss(ctx);
    const band = ctx.createBiquadFilter();
    band.type = "bandpass";
    band.frequency.value = 1400 + Math.random() * 2600;
    const g = ctx.createGain();
    const when = at + Math.random() * 0.75;
    g.gain.setValueAtTime(0.05 + Math.random() * 0.05, when);
    g.gain.exponentialRampToValueAtTime(0.0001, when + 0.045);
    s.connect(band).connect(g).connect(to);
    s.start(when, Math.random() * 0.8);
    s.stop(when + 0.06);
  }
}
