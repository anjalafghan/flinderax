// Small entrances done with the Web Animations API.
import { dealParams } from "./layout";
import { prefersReducedMotion } from "@/utils/motion";

export const reduced = () => prefersReducedMotion();

/** Polaroids dealt onto the wall at seeded angles, one after another. */
export function dealIn(root: ParentNode, seed: number): void {
  if (reduced()) return;
  root
    .querySelectorAll<HTMLElement>(".y-photos > .y-polaroid")
    .forEach((el, i) => {
      if (typeof el.animate !== "function") return;
      const { rot, dx, delay } = dealParams(seed, i);
      el.animate(
        [
          {
            transform: `translate(${dx}px, -90px) rotate(${rot}deg) scale(1.08)`,
            opacity: 0,
          },
          { transform: "none", opacity: 1 },
        ],
        {
          duration: 560,
          delay,
          easing: "cubic-bezier(.2,.8,.25,1.15)",
          fill: "backwards",
        },
      );
    });
}

/** The jar shaken: a gust goes along the string of lights, out from over the jar. */
export function stirLights(root: ParentNode, from: number): void {
  if (reduced()) return;
  root.querySelectorAll<HTMLElement>(".yl-at").forEach((at) => {
    const bulb = at.firstElementChild as HTMLElement | null;
    if (!bulb || typeof bulb.animate !== "function") return;
    const off = at.getBoundingClientRect().left - from;
    const far = Math.min(1, Math.abs(off) / 900);
    const swing = (24 - 15 * far) * (off < 0 ? 1 : -1);
    bulb.animate(
      [0, 1, -0.72, 0.46, -0.27, 0.12, 0].map((k) => ({ transform: `rotate(${(swing * k).toFixed(1)}deg)` })),
      { duration: 2100, delay: far * 620, easing: "ease-in-out", composite: "add" },
    );
  });
}

/** Month stickers pressed on one by one. */
export function pressStickers(root: ParentNode): void {
  if (reduced()) return;
  root.querySelectorAll<HTMLElement>(".m-stickers span").forEach((s, i) => {
    if (typeof s.animate !== "function") return;
    s.animate(
      [
        { scale: "0", opacity: 0 },
        { scale: "1", opacity: 1 },
      ],
      {
        duration: 340,
        delay: 180 + i * 55,
        easing: "cubic-bezier(.3,.6,.3,1.4)",
        fill: "backwards",
      },
    );
  });
}

export type Turn = "next" | "prev";

/** The month sheet turns like a page: it swings away from the spine, the next one swings in. */
export function turnOut(sheet: HTMLElement, dir: Turn): Promise<void> {
  if (reduced() || typeof sheet.animate !== "function")
    return Promise.resolve();
  const a = sheet.animate(
    [
      { transform: "rotateY(0)", opacity: 1 },
      { transform: `rotateY(${dir === "next" ? -62 : 62}deg)`, opacity: 0.1 },
    ],
    { duration: 260, easing: "cubic-bezier(.5,0,.8,.4)", fill: "forwards" },
  );
  sheet.style.transformOrigin = dir === "next" ? "left center" : "right center";
  return a.finished.then(
    () => undefined,
    () => undefined,
  );
}

export function turnIn(sheet: HTMLElement, dir: Turn): void {
  if (reduced() || typeof sheet.animate !== "function") return;
  sheet.style.transformOrigin = dir === "next" ? "right center" : "left center";
  sheet.animate(
    [
      { transform: `rotateY(${dir === "next" ? 40 : -40}deg)`, opacity: 0 },
      { transform: "rotateY(0)", opacity: 1 },
    ],
    { duration: 340, easing: "cubic-bezier(.2,.7,.2,1)" },
  );
}
