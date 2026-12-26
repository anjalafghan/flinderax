// A real letter fold: the finished card is cut into strips hinged along their creases, folded flat into
// one, then opened crease by crease. The strips are copies laid exactly over the card, which takes
// their place once it is flat.

const STRIPS = 4;

export interface Unfold {
  /** Every animation in it, so a tap can finish them. */
  animations: Animation[];
  done: Promise<void>;
}

export function unfold(card: HTMLElement, host: HTMLElement, o: { delay?: number; speed?: number; tint: string }): Unfold | null {
  if (typeof card.animate !== "function") return null;
  const { delay = 0, speed = 1, tint } = o;
  const w = card.offsetWidth;
  const h = card.offsetHeight;
  if (!w || !h) return null;
  const box = card.getBoundingClientRect();
  const cx = box.left + box.width / 2;
  // Long cards run off the screen: fold only what can be seen, plus a little.
  const seen = Math.min(h, Math.max(240, innerHeight - box.top + 60));
  const strip = seen / STRIPS;
  const animations: Animation[] = [];
  const play = (el: HTMLElement, frames: Keyframe[], opts: KeyframeAnimationOptions) => {
    const a = el.animate(frames, { fill: "both", ...opts });
    animations.push(a);
    return a;
  };

  const stage = document.createElement("div");
  stage.className = "fold";
  stage.inert = true;
  stage.setAttribute("aria-hidden", "true"); // the real card is the one that is read
  Object.assign(stage.style, { left: `${cx - w / 2}px`, top: `${box.top}px`, width: `${w}px`, height: `${seen}px` });

  const copy = card.cloneNode(true) as HTMLElement;
  copy.querySelectorAll("[id]").forEach((n) => n.removeAttribute("id"));
  copy.removeAttribute("aria-labelledby");
  copy.classList.remove("is-arriving");
  copy.querySelectorAll(".slip-cover").forEach((n) => n.remove());

  const step = 105 * speed;
  const open = 400 * speed;
  let parent: HTMLElement = stage;
  for (let i = 0; i < STRIPS; i++) {
    const p = document.createElement("div");
    p.className = "fold-strip";
    Object.assign(p.style, { top: i === 0 ? "0" : `${strip}px`, height: `${strip}px` });
    const face = document.createElement("div");
    face.className = "fold-face";
    const inner = (i === STRIPS - 1 ? copy : copy.cloneNode(true)) as HTMLElement;
    Object.assign(inner.style, { position: "absolute", left: "0", top: `${-i * strip}px`, width: `${w}px`, height: `${h}px`, margin: "0", transform: "none" });
    const shade = document.createElement("div");
    shade.className = "fold-shade";
    face.append(inner, shade);
    const back = document.createElement("div");
    back.className = "fold-back";
    back.style.background = tint;
    p.append(face, back);
    parent.appendChild(p);
    parent = p;
    if (i === 0) continue;
    // Folded one way, then the other, like a note passed in class.
    const flat = i % 2 ? 179 : -179;
    play(p, [{ transform: `rotateX(${flat}deg)` }, { transform: "rotateX(-7deg)", offset: 0.82 }, { transform: "rotateX(0deg)" }], {
      delay: delay + (i - 1) * step,
      duration: open,
      easing: "cubic-bezier(.3,.75,.3,1)",
    });
    play(shade, [{ opacity: 0.55 }, { opacity: 0 }], { delay: delay + (i - 1) * step, duration: open, easing: "ease-out" });
  }
  const total = delay + (STRIPS - 2) * step + open;
  // The folded note is small and turned; it grows to the card's own size as it opens.
  const rest = getComputedStyle(card).transform;
  play(
    stage,
    [
      { transform: "scale(.36) rotate(-9deg)", opacity: 0 },
      { transform: "scale(.4) rotate(-7deg)", opacity: 1, offset: 0.08 },
      { transform: "scale(1.03) rotate(.6deg)", opacity: 1, offset: 0.8 },
      { transform: rest === "none" ? "none" : rest, opacity: 1 },
    ],
    { delay, duration: total - delay, easing: "cubic-bezier(.25,.8,.3,1)" },
  );
  host.appendChild(stage);
  const hide = card.animate([{ opacity: 0 }, { opacity: 0 }], { duration: total, fill: "both" });
  animations.push(hide);
  const done = Promise.all(animations.map((a) => a.finished.catch(() => undefined))).then(() => {
    hide.cancel();
    stage.remove();
  });
  return { animations, done };
}
