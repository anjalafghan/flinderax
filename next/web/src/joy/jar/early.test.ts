import { describe, expect, test } from "bun:test";
import { makeEarly } from "./early";

describe("makeEarly", () => {
  test("on the jar's page it asks at once, and the first load takes that answer once", async () => {
    let calls = 0;
    const fetch = () => Promise.resolve(++calls);
    const take = makeEarly(fetch, true, () => 0);
    expect(calls).toBe(1);
    expect(await take()).toBe(1);
    expect(calls).toBe(1);
    expect(await take()).toBe(2); // later loads ask afresh
  });
  test("elsewhere (preloaded from Today, another Dates page) it asks nothing early", async () => {
    let calls = 0;
    const take = makeEarly(() => Promise.resolve(++calls), false, () => 0);
    expect(calls).toBe(0);
    expect(await take()).toBe(1);
  });
  test("an early answer left too long is not used", async () => {
    let calls = 0;
    let now = 0;
    const take = makeEarly(() => Promise.resolve(++calls), true, () => now);
    now = 60_000;
    expect(await take()).toBe(2);
  });
  test("an early failure is not left unhandled; the load asks again", async () => {
    let calls = 0;
    const take = makeEarly(() => (++calls === 1 ? Promise.reject(new Error("offline")) : Promise.resolve(calls)), true, () => 0);
    await new Promise((r) => setTimeout(r, 0));
    expect(await take()).toBe(2);
  });
});
