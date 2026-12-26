import { afterEach, describe, expect, test } from "bun:test";
import { act, cleanup, screen } from "@testing-library/react";

import api from "@/services/api";
import { mockApi, renderPage } from "@/test/page";
import { Freshness } from "./Freshness";
import { hdfc } from "./testData";

afterEach(cleanup);

describe("Freshness", () => {
  test("names the account, its source and time, then when the page was refreshed", () => {
    const d = new Date();
    d.setHours(10, 4, 0, 0);
    mockApi({});
    renderPage(<Freshness account={{ ...hdfc, balance_as_of: d.toISOString() }} updatedAt={Date.now() - 2 * 60_000} />);
    // Today's 10:04, or "yesterday 10:04" when the test runs before it; either way the source and clock show.
    expect(screen.getByText(/^HDFC from bank text, (10:04 today|yesterday 10:04)/)).toBeTruthy();
    expect(screen.getByText("· Refreshed 2 min ago")).toBeTruthy();
  });

  test("re-renders every 60 seconds", () => {
    const realSet = globalThis.setInterval;
    let tick: (() => void) | null = null;
    let every = 0;
    globalThis.setInterval = ((fn: () => void, ms: number) => {
      tick = fn;
      every = ms;
      return 1;
    }) as unknown as typeof setInterval;
    try {
      mockApi({});
      renderPage(<Freshness account={hdfc} updatedAt={Date.now()} />);
      expect(every).toBe(60_000);
      expect(screen.getByText("· Refreshed just now")).toBeTruthy();
      const real = Date.now;
      Date.now = () => real() + 5 * 60_000;
      const RealDate = globalThis.Date;
      const later = new RealDate(real() + 5 * 60_000);
      globalThis.Date = class extends RealDate {
        constructor(...a: unknown[]) {
          // @ts-expect-error pass-through
          super(...(a.length ? a : [later.getTime()]));
        }
      } as DateConstructor;
      try {
        act(() => tick?.());
      } finally {
        globalThis.Date = RealDate;
        Date.now = real;
      }
      expect(screen.getByText("· Refreshed 5 min ago")).toBeTruthy();
    } finally {
      globalThis.setInterval = realSet;
    }
  });

  test("nothing without an account", () => {
    mockApi({});
    const { container } = renderPage(<Freshness account={undefined} updatedAt={0} />);
    expect(container.textContent).toBe("");
  });

  test("estimate_names_the_texts_since", async () => {
    const d = new Date();
    d.setDate(d.getDate() - 3);
    mockApi({ "/api/accounts": [{ account_id: hdfc.account_id, moves_since: 2 }] });
    renderPage(<Freshness account={{ ...hdfc, balance_source: "statement", balance_as_of: d.toISOString() }} updatedAt={Date.now()} />);
    expect(await screen.findByText(/^HDFC estimated: statement \d+ \w{3} \+ 2 texts since/)).toBeTruthy();
  });

  test("offline_copy_shows_its_saved_time", async () => {
    const saved = new Date();
    saved.setHours(9, 12, 0, 0);
    // A copy the service worker kept (public/sw.js marks it with these two headers).
    globalThis.fetch = (async () =>
      new Response("[]", { status: 200, headers: { "x-joy-offline": "1", "x-joy-saved-at": String(saved.getTime()) } })) as unknown as typeof fetch;
    await api.get("/api/dashboard/summary");
    renderPage(<Freshness account={hdfc} updatedAt={Date.now()} />);
    expect(screen.getByText(/^· Offline, from (09:12|yesterday 09:12)$/)).toBeTruthy();
    expect(document.body.textContent).not.toContain("Refreshed");
    // Another read's live answer says nothing about the plan: its copy keeps its mark.
    globalThis.fetch = (async () => new Response("[]", { status: 200 })) as unknown as typeof fetch;
    await act(async () => {
      await api.get("/api/today");
    });
    expect(document.body.textContent).not.toContain("Refreshed");
    // The plan's own live answer ends it.
    mockApi({});
    globalThis.fetch = (async () => new Response("[]", { status: 200 })) as unknown as typeof fetch;
    await act(async () => {
      await api.get("/api/dashboard/summary");
    });
    expect(screen.getByText(/Refreshed just now/)).toBeTruthy();
  });
});
