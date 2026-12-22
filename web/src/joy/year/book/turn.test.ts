import { expect, test } from "bun:test";

import { copyOf, cut, pose, turnSheet } from "./turn";

const BENT = 7;

test("the sheet lies flat at both ends, bends between, and never dips into the page below", () => {
  expect(pose(0)).toEqual({ base: 0, add: -0 });
  expect(pose(1).base).toBe(180);
  expect(Math.abs(pose(1).add)).toBeLessThan(1e-9);
  expect(pose(0.5).add).toBeLessThan(0);
  for (let t = 0; t <= 1; t += 0.01) {
    const free = pose(t).base + BENT * pose(t).add;
    expect(free).toBeGreaterThanOrEqual(-1e-9);
    expect(free).toBeLessThanOrEqual(180);
  }
});

test("a copy of a page keeps its look and none of its names", () => {
  const page = document.createElement("article");
  page.id = "page";
  page.innerHTML = '<h2 id="h">Our October</h2><svg><path id="glow"></path></svg>';
  const c = copyOf(page);
  expect(c.id).toBe("");
  expect(c.querySelector("h2")!.id).toBe("");
  expect(c.textContent).toContain("Our October");
  expect(page.querySelector("h2")!.id).toBe("h");
});

test("a strip carries only the pop-ups that reach into it, and the page keeps them all in order", () => {
  const page = document.createElement("article");
  page.innerHTML = '<ol><li class="bp" data-down="0 90">a</li><li class="bp" data-down="80 200">b</li><li class="bp" data-down="300 400">c</li></ol>';
  expect(cut(page, "down", 0, 100).textContent).toBe("ab");
  expect(cut(page, "down", 210, 290).textContent).toBe("");
  expect(cut(page, "down", 290, 380).textContent).toBe("c");
  expect(page.textContent).toBe("abc");
});

test("where nothing can move, the turn is over at once and leaves nothing behind", async () => {
  const body = document.createElement("div");
  body.animate = undefined as unknown as typeof body.animate;
  await turnSheet({ body, bind: "side", dir: "next", front: document.createElement("div"), back: null, box: { left: 0, top: 0, width: 10, height: 10 }, ms: 10 });
  expect(body.childElementCount).toBe(0);
});
