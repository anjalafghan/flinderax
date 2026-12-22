// A page that really turns: the sheet is cut into strips, each hinged on the one before, so the paper
// bends as it lifts and lands. The strips hold copies of the two faces and are thrown away at the end;
// the live pages stay underneath and are never touched.

export type Dir = "next" | "prev";
/** Where the binding is: down the middle of an open book, or along the top of a flip pad. */
export type Bind = "side" | "top";

const STRIPS = 8;
const STEPS = 20;
/** How far the free edge trails the binding at its most bent, in degrees. */
const BEND = 34;

const ease = (t: number) => (t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2);

/** The angles of the sheet at `t` (0 lying, 1 turned over): the strip at the binding, and what each later strip adds. */
export function pose(t: number): { base: number; add: number } {
  return { base: 180 * ease(t), add: (-BEND * Math.sin(Math.PI * t) ** 2) / (STRIPS - 1) };
}

/** A still copy of a page: no ids to clash, nothing to tap, nothing that moves. */
export function copyOf(page: HTMLElement): HTMLElement {
  const c = page.cloneNode(true) as HTMLElement;
  c.removeAttribute("id");
  c.querySelectorAll("[id]").forEach((el) => {
    // Drawings point at their own gradients by id; only the page's own names have to go.
    if (!(el instanceof SVGElement)) el.removeAttribute("id");
  });
  // Where each folded pop-up lies, so a strip carries only the ones it shows: a drawing is heavy to copy.
  const pops = c.querySelectorAll<HTMLElement>(".bp");
  page.querySelectorAll<HTMLElement>(".bp").forEach((el, i) => {
    const w = el.querySelector<HTMLElement>(".bp-hit")?.offsetWidth ?? 0;
    pops[i]!.dataset.across = `${el.offsetLeft - w} ${el.offsetLeft + w}`;
    pops[i]!.dataset.down = `${el.offsetTop - 1.6 * w} ${el.offsetTop + w}`;
  });
  c.classList.add("bk-copy");
  c.style.width = `${page.offsetWidth}px`;
  c.style.height = `${page.offsetHeight}px`;
  return c;
}

/** A copy of the copy with only the pop-ups that reach into this strip. */
export function cut(of: HTMLElement, way: "across" | "down", from: number, to: number): HTMLElement {
  const pops = [...of.querySelectorAll<HTMLElement>(".bp")];
  const spots = pops.map((el) => ({ el, home: el.parentNode, after: el.nextSibling }));
  const away = spots.filter(({ el }) => {
    const [a = 0, b = 0] = (el.dataset[way] ?? "").split(" ").map(Number);
    return b < from || a > to;
  });
  // Taken out before copying, not after: the copying is what costs.
  away.forEach(({ el }) => el.remove());
  const c = of.cloneNode(true) as HTMLElement;
  away.reverse().forEach(({ el, home, after }) => home?.insertBefore(el, after));
  return c;
}

export interface Turn {
  /** The pages' box: the sheet is put in it and taken out again. */
  body: HTMLElement;
  bind: Bind;
  dir: Dir;
  /** What shows on the sheet before it passes upright, and after. Without a back it is blank paper. */
  front: HTMLElement;
  back: HTMLElement | null;
  /** The box of the sheet, in the body's own units. */
  box: { left: number; top: number; width: number; height: number };
  ms: number;
}

/** Turns one sheet. Resolves when it has landed and is gone. */
export function turnSheet({ body, bind, dir, front, back, box, ms }: Turn): Promise<void> {
  if (typeof body.animate !== "function") return Promise.resolve();
  const side = bind === "side";
  const long = side ? box.width : box.height;
  const strip = long / STRIPS;
  const sheet = document.createElement("div");
  sheet.className = `bk-sheet bk-sheet-${bind}`;
  sheet.setAttribute("aria-hidden", "true");
  sheet.inert = true;
  Object.assign(sheet.style, { left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px` });

  const face = (of: HTMLElement | null, kind: "front" | "back", i: number) => {
    const f = document.createElement("div");
    f.className = `bk-face bk-face-${kind}`;
    if (of) {
      // Seen from behind, a side-bound sheet runs the other way; a flip pad's back reads upside down, as it should.
      const from = kind === "front" || !side ? i * strip : long - (i + 1) * strip;
      const c = cut(of, side ? "across" : "down", from, from + strip);
      c.style.transform = side ? `translateX(${-from}px)` : `translateY(${-from}px)`;
      f.append(c);
    }
    const shade = document.createElement("i");
    shade.className = "bk-shade";
    f.append(shade);
    return f;
  };

  const strips: HTMLElement[] = [];
  let into: HTMLElement = sheet;
  for (let i = 0; i < STRIPS; i++) {
    const s = document.createElement("div");
    s.className = "bk-strip";
    // A hair of overlap: without it the seams between the strips shine through.
    if (side) Object.assign(s.style, { left: i ? `${strip}px` : "0", width: `${strip + 0.6}px`, height: "100%" });
    else Object.assign(s.style, { top: i ? `${strip}px` : "0", height: `${strip + 0.6}px`, width: "100%" });
    s.append(face(front, "front", i), face(back, "back", i));
    into.append(s);
    into = s;
    strips.push(s);
  }
  body.append(sheet);

  const axis = side ? "rotateY" : "rotateX";
  const sign = side ? -1 : 1;
  const times = Array.from({ length: STEPS + 1 }, (_, k) => k / STEPS);
  const at = (t: number) => pose(dir === "next" ? t : 1 - t);
  const opts: KeyframeAnimationOptions = { duration: ms, easing: "linear", fill: "both" };
  const runs = strips.map((s, i) => s.animate(times.map((t) => ({ transform: `${axis}(${(sign * (i ? at(t).add : at(t).base)).toFixed(2)}deg)` })), opts));
  // Paper falling away from the light goes dark, and is lit again as it lands.
  sheet.querySelectorAll<HTMLElement>(".bk-shade").forEach((el) => el.animate(times.map((t) => ({ opacity: 0.42 * Math.sin(Math.PI * t) })), opts));
  // A flip pad's sheet goes over the top and out of sight.
  if (!side) sheet.animate(times.map((t) => ({ opacity: Math.min(1, Math.max(0, (178 - at(t).base) / 60)) })), opts);

  return Promise.race([
    Promise.all(runs.map((r) => r.finished)).then(
      () => undefined,
      () => undefined,
    ),
    // A page in the background gets no frames: the sheet still has to go.
    new Promise<void>((done) => setTimeout(done, ms + 400)),
  ]).then(() => sheet.remove());
}
