import { expect, test } from "bun:test";

import { Curl, ROLL, copyOf, foldAt, type Pt } from "./curl";

const page = { w: 340, h: 600 };
const corner: Pt = { x: 340, y: 580 };

/** Where a point of the paper ends up: past the fold it goes round the roll and lies back over the page. */
function lands(p: Pt, to: Pt): Pt {
  const f = foldAt(corner, to, page);
  const d = (p.x - f.at.x) * f.n.x + (p.y - f.at.y) * f.n.y - f.a;
  if (d <= 0) return p;
  const across = d >= Math.PI * f.r ? -(d - Math.PI * f.r) : f.r * Math.sin(d / f.r);
  return { x: p.x + (across - d) * f.n.x, y: p.y + (across - d) * f.n.y };
}

test("the edge you hold is where your finger is", () => {
  for (const to of [{ x: 250, y: 500 }, { x: 120, y: 420 }, { x: 0, y: 560 }, { x: -200, y: 570 }]) {
    const at = lands(corner, to);
    expect(at.x).toBeCloseTo(to.x, 4);
    expect(at.y).toBeCloseTo(to.y, 4);
  }
});

test("the binding never lets go, however hard the corner is pulled", () => {
  for (let x = -340; x <= 340; x += 20)
    for (let y = -400; y <= 1000; y += 50)
      for (const end of [{ x: 0, y: 0 }, { x: 0, y: page.h }]) {
        const at = lands(end, { x, y });
        expect(Math.hypot(at.x - end.x, at.y - end.y)).toBeLessThan(0.01);
      }
});

test("flat at both ends: no roll before it is lifted, none once it lies turned over", () => {
  expect(foldAt(corner, corner, page).r).toBe(0);
  expect(foldAt(corner, { x: 40, y: 500 }, page).r).toBe(ROLL);
  const over = foldAt(corner, { x: -340, y: 580 }, page);
  expect(over.r).toBeCloseTo(0, 5);
  // The fold has come to the binding.
  expect(over.at.x + over.a).toBeCloseTo(0, 5);
});

test("a copy of a page keeps its look and none of its names", () => {
  const el = document.createElement("article");
  el.id = "page";
  el.innerHTML = '<h2 id="h">Our October</h2><svg><path id="glow"></path></svg>';
  const c = copyOf(el);
  expect(c.id).toBe("");
  expect(c.querySelector("h2")!.id).toBe("");
  expect(c.textContent).toContain("Our October");
  expect(el.querySelector("h2")!.id).toBe("h");
});

test("a page in the air is only a picture, and leaves nothing behind", () => {
  const host = document.createElement("div");
  const front = document.createElement("article");
  front.innerHTML = "<button>Cat café</button>";
  const c = new Curl({ ...page, host, front, back: null }, corner);
  c.hold({ x: 100, y: 500 });
  expect(host.firstElementChild!.getAttribute("aria-hidden")).toBe("true");
  expect((host.firstElementChild as HTMLElement).inert).toBe(true);
  c.clear();
  expect(host.childElementCount).toBe(0);
});
