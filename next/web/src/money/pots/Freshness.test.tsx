import { afterEach, describe, expect, test } from "bun:test";
import { act, cleanup, render, screen } from "@testing-library/react";

import { Freshness } from "./Freshness";
import { hdfc } from "./testData";

afterEach(cleanup);

describe("Freshness", () => {
  test("names the account, its source and time, then when the page was refreshed", () => {
    const d = new Date();
    d.setHours(10, 4, 0, 0);
    render(<Freshness account={{ ...hdfc, balance_as_of: d.toISOString() }} updatedAt={Date.now() - 2 * 60_000} />);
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
      render(<Freshness account={hdfc} updatedAt={Date.now()} />);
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
    const { container } = render(<Freshness account={undefined} updatedAt={0} />);
    expect(container.textContent).toBe("");
  });
});
