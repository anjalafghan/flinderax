import { describe, expect, test } from "bun:test";
import { forgetEarly, makeEarly } from "./early";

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

describe("makeEarly and the signed-in person (re-review n1)", () => {
  test("an early answer is only ever given to the session that asked for it", async () => {
    let calls = 0;
    let session: string | null = "s_a";
    const take = makeEarly(() => Promise.resolve(`${session}:${++calls}`), true, () => 0, () => session);
    session = "s_b";
    expect(await take()).toBe("s_b:2");
  });
  test("forgetEarly drops every early answer (sign out, sign in)", async () => {
    let calls = 0;
    const take = makeEarly(() => Promise.resolve(++calls), true, () => 0, () => "s_a");
    forgetEarly();
    expect(await take()).toBe(2);
  });
});
