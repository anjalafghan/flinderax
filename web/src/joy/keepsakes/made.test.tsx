import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { keepsakeOf } from "./made";
import { Pack } from "./pack";
import { SceneButton } from "./Scene";
import type { Made } from "./scene-types";

const made = (over: Partial<Made> = {}): Made => ({ id: 67, name: "A plate under a lamp", open: "Switch on the lamp", close: "Turn it off", width: 616, height: 537, moment: 2, turn: 4, still: "/s/67.webp?exp=1", pack: "/s/67.pack?exp=1", ...over });
const realFetch = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const packed = (order: number[]) => {
  const b = new Uint8Array(8 + order.length * 8 + order.length * 3);
  const v = new DataView(b.buffer);
  v.setUint32(0, 0x4b535031);
  v.setUint32(4, order.length, true);
  order.forEach((f, i) => {
    v.setUint32(8 + i * 8, f, true);
    v.setUint32(12 + i * 8, 3, true);
  });
  return b;
};
/** Serves `bytes` a few at a time, the way a slow line does. */
const serve = (bytes: Uint8Array, piece: number) => {
  globalThis.fetch = (() =>
    Promise.resolve(
      new Response(
        new ReadableStream({
          start(c) {
            for (let i = 0; i < bytes.length; i += piece) c.enqueue(bytes.slice(i, i + piece));
            c.close();
          },
        }),
      ),
    )) as unknown as typeof fetch;
};

describe("which keepsake a date shows", () => {
  test("the one made for the date wins over its slip's drawing", () => {
    expect(keepsakeOf(made(), "cat café")?.made?.id).toBe(67);
    expect(keepsakeOf(undefined, "cat café")?.id).toBe("catcafe");
    expect(keepsakeOf(null, "a dinner")).toBeNull();
  });
  test("a refreshed page keeps the same object, and a new version is a new one", () => {
    expect(keepsakeOf(made(), "x")).toBe(keepsakeOf(made(), "x"));
    expect(keepsakeOf(made({ still: "/s/new.webp" }), "x")).not.toBe(keepsakeOf(made(), "x"));
  });
});

describe("the pack", () => {
  test("reads frames however the bytes are cut", async () => {
    for (const piece of [1, 7, 1000]) {
      serve(packed([0, 1, 2, 4, 3, 5]), piece);
      const p = new Pack("/p");
      await p.ready(6);
      expect([p.got, p.count, p.failed]).toEqual([6, 6, false]);
    }
  });
  test("a cut-off download keeps what came, and says so", async () => {
    serve(packed([0, 1, 2, 4, 3, 5]).slice(0, -4), 16);
    const p = new Pack("/p");
    await p.ready(6);
    expect([p.got, p.failed]).toEqual([4, true]);
    // Frames 0, 1 (the moment), 2 and 4 of the turn 2..5 are here: 3 and 5 borrow a neighbour, round the end too.
    expect(p.nearest(3, 2, 6, true)).toBe(4);
    expect(p.nearest(5, 2, 6, true)).toBe(2);
  });
  test("something that is not a pack never throws", async () => {
    serve(new TextEncoder().encode("<html>sign in</html>"), 100);
    const p = new Pack("/p");
    await p.ready(1);
    expect([p.got, p.failed]).toEqual([0, true]);
  });
});

test("nothing but the still loads until it is touched, and it says what touching does", () => {
  const asked: string[] = [];
  globalThis.fetch = ((u: string) => (asked.push(u), new Promise(() => {}))) as unknown as typeof fetch;
  const { container } = render(<SceneButton scene={keepsakeOf(made(), "")!} what="A dinner, 2 Jan" />);
  const b = screen.getByRole("button", { name: "A plate under a lamp, from A dinner, 2 Jan. Switch on the lamp." });
  expect(container.querySelector("img")?.getAttribute("src")).toBe("/s/67.webp?exp=1");
  expect(asked).toEqual([]);
  fireEvent.click(b);
  expect(asked).toEqual(["/s/67.pack?exp=1"]);
  expect(b.getAttribute("aria-expanded")).toBe("true");
  expect(b.getAttribute("aria-label")).toContain("Turn it off");
});
