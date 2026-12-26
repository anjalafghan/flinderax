import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { describe, expect, test } from "bun:test";

import { queryOf } from "@/services/saved";

const ORIGIN = "https://joy.test";
const SUMMARY = "/api/dashboard/summary";
const source = readFileSync(new URL("../public/sw.js", import.meta.url), "utf8")
  // The waits, short enough for a test.
  .replace("NETWORK_TIMEOUT_MS = 2000", "NETWORK_TIMEOUT_MS = 20")
  .replace("PAGE_TIMEOUT_MS = 1500", "PAGE_TIMEOUT_MS = 20");
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const abs = (r: Request | string) => new URL(typeof r === "string" ? r : r.url, ORIGIN).href;

/** public/sw.js with its own caches and a network the test answers: `net[path]` is what the line does. */
function worker(net: Record<string, () => Promise<Response>>, brokenPut = false) {
  const stores = new Map<string, Map<string, Response>>();
  const open = async (name: string) => {
    const store = stores.get(name) ?? new Map<string, Response>();
    stores.set(name, store);
    return {
      match: async (r: Request | string) => store.get(abs(r))?.clone(),
      put: async (r: Request | string, res: Response) => {
        if (brokenPut) throw new Error("quota exceeded");
        store.set(abs(r), res);
      },
      keys: async () => [...store.keys()].map((u) => new Request(u)),
      delete: async (r: Request | string) => store.delete(abs(r)),
    };
  };
  const asked: string[] = [];
  const told: { type: string; url: string; ok: boolean }[] = [];
  const on: Record<string, (e: unknown) => void> = {};
  runInNewContext(source, {
    self: {
      addEventListener: (t: string, f: (e: unknown) => void) => (on[t] = f),
      location: { origin: ORIGIN },
      clients: { get: async () => ({ postMessage: (m: (typeof told)[number]) => told.push(m) }), claim: async () => {} },
      skipWaiting: async () => {},
    },
    caches: { open, delete: async (n: string) => stores.delete(n), keys: async () => [...stores.keys()] },
    crypto, TextEncoder, Headers, Request, Response, URL, Date, setTimeout,
    fetch: (r: Request | string) => {
      const path = new URL(abs(r)).pathname;
      asked.push(path);
      return net[path]?.() ?? Promise.reject(new TypeError("no signal"));
    },
  });
  const go = (path: string, init: { method?: string; mode?: string } = {}) => {
    let answer: Promise<Response> | undefined;
    const request = { url: ORIGIN + path, method: init.method ?? "GET", mode: init.mode ?? "cors", headers: new Headers({ "x-session-id": "s_1" }) };
    on.fetch!({ request, clientId: "tab", respondWith: (p: Promise<Response>) => (answer = p), waitUntil: (p: Promise<unknown>) => void p.catch(() => {}) });
    return answer!;
  };
  return { go, asked, told, open, say: (data: unknown) => on.message!({ data, waitUntil: () => {} }) };
}
const after = (ms: number, body: string) => () => sleep(ms).then(() => new Response(body));
const marks = (r: Response) => [r.headers.get("x-joy-offline"), r.headers.get("x-joy-slow")];

describe("kept reads", () => {
  test("a cache write failure preserves the successful live response", async () => {
    const w = worker({ [SUMMARY]: after(0, "live") }, true);
    expect(await (await w.go(SUMMARY)).text()).toBe("live");
  });

  test("with nothing saved a slow answer is waited for, not refused", async () => {
    const w = worker({ [SUMMARY]: after(60, "live") });
    expect(await (await w.go(SUMMARY)).text()).toBe("live");
  });

  test("a slow line shows the saved copy, then hands over the live answer without asking twice", async () => {
    const net = { [SUMMARY]: after(0, "old") };
    const w = worker(net);
    await w.go(SUMMARY);
    net[SUMMARY] = after(60, "new");
    const first = await w.go(SUMMARY);
    expect([await first.text(), ...marks(first)]).toEqual(["old", "1", "1"]);
    await sleep(80);
    expect(w.told).toEqual([{ type: "late", url: ORIGIN + SUMMARY, ok: true }]);
    const second = await w.go(SUMMARY);
    expect([await second.text(), ...marks(second)]).toEqual(["new", null, null]);
    expect(w.asked.length).toBe(2);
  });

  test("no signal shows the saved copy as offline", async () => {
    const net: Record<string, () => Promise<Response>> = { [SUMMARY]: after(0, "old") };
    const w = worker(net);
    await w.go(SUMMARY);
    delete net[SUMMARY];
    const res = await w.go(SUMMARY);
    expect([await res.text(), ...marks(res)]).toEqual(["old", "1", null]);
  });

  test("a slow answer that fails is told, so the page stops saying it is coming", async () => {
    const net: Record<string, () => Promise<Response>> = { [SUMMARY]: after(0, "old") };
    const w = worker(net);
    await w.go(SUMMARY);
    net[SUMMARY] = () => sleep(40).then(() => new Response("busy", { status: 503 }));
    await w.go(SUMMARY);
    await sleep(50);
    expect(w.told.map((m) => m.ok)).toEqual([false]);
  });

  test("after a change the old numbers are not shown again: the live ones are waited for", async () => {
    const net = { [SUMMARY]: after(0, "before") };
    const w = worker(net);
    await w.go(SUMMARY);
    await sleep(3);
    expect(w.go("/api/moves/record", { method: "POST" })).toBeUndefined();
    await sleep(3);
    net[SUMMARY] = after(60, "after");
    expect(await (await w.go(SUMMARY)).text()).toBe("after");
  });

  test("a late answer asked for before a change is not handed over after it", async () => {
    const net = { [SUMMARY]: after(0, "old") };
    const w = worker(net);
    await w.go(SUMMARY);
    net[SUMMARY] = after(40, "before the change");
    await w.go(SUMMARY);
    w.go("/api/moves/record", { method: "POST" });
    await sleep(60);
    net[SUMMARY] = after(0, "after the change");
    expect(await (await w.go(SUMMARY)).text()).toBe("after the change");
  });

  test("signing out drops an answer waiting to be collected", async () => {
    const net = { [SUMMARY]: after(0, "old") };
    const w = worker(net);
    await w.go(SUMMARY);
    net[SUMMARY] = after(30, "mine");
    await w.go(SUMMARY);
    await sleep(40);
    w.say({ type: "logout" });
    net[SUMMARY] = after(0, "asked again");
    expect(await (await w.go(SUMMARY)).text()).toBe("asked again");
  });

  test("every kept read names the query it feeds", () => {
    const paths = [SUMMARY, "/api/today", "/api/bills/soon", "/api/goals", "/api/ingest/transactions?month=2026-12", "/api/dates/kept", "/api/dates/year/2026", "/api/joy/summary"];
    const kept = source.slice(source.indexOf("const KEEP = ["), source.indexOf("];", source.indexOf("const KEEP = [")));
    expect(kept.match(/^ {2}\//gm)?.length).toBe(7);
    for (const p of paths) expect(queryOf(p), p).not.toBeNull();
    expect(queryOf("/api/ingest/transactions?month=2026-12")?.queryKey).toEqual(["transactions", "2026-12"]);
  });
});

describe("the app itself", () => {
  const page = (chunk: string) => () => Promise.resolve(new Response(`<script src="/${chunk}"></script>`, { headers: { "content-type": "text/html" } }));

  test("a built file is asked for once", async () => {
    const w = worker({ "/chunk-aaaaaaa1.js": after(0, "code") });
    await w.go("/chunk-aaaaaaa1.js");
    expect(await (await w.go("/chunk-aaaaaaa1.js")).text()).toBe("code");
    expect(w.asked.length).toBe(1);
  });

  test("the page sent in place of a missing script is never kept as that script", async () => {
    const net = { "/chunk-aaaaaaa1.js": page("x") };
    const w = worker(net);
    await w.go("/chunk-aaaaaaa1.js");
    net["/chunk-aaaaaaa1.js"] = after(0, "code");
    expect(await (await w.go("/chunk-aaaaaaa1.js")).text()).toBe("code");
  });

  test("a slow line opens the kept page, and a new one is kept only with its script", async () => {
    const net: Record<string, () => Promise<Response>> = { "/index.html": page("chunk-aaaaaaa1.js"), "/chunk-aaaaaaa1.js": after(0, "one") };
    const w = worker(net);
    const nav = () => w.go("/money", { mode: "navigate" }).then((r) => r.text());
    await nav();
    await sleep(10);
    // A new release, whose script does not come through.
    net["/index.html"] = page("chunk-bbbbbbb2.js");
    await nav();
    await sleep(10);
    const slow = page("chunk-bbbbbbb2.js");
    net["/index.html"] = () => sleep(60).then(slow);
    expect(await nav()).toContain("chunk-aaaaaaa1.js");
    // Once it does, the new page opens.
    net["/chunk-bbbbbbb2.js"] = after(0, "two");
    await sleep(80);
    await nav();
    await sleep(80);
    expect(await nav()).toContain("chunk-bbbbbbb2.js");
  });
});
