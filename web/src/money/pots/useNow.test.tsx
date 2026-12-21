import { afterEach, describe, expect, test } from "bun:test";
import { act, cleanup, renderHook } from "@testing-library/react";

import { useNow } from "./useNow";

afterEach(cleanup);

function setVisibility(state: "visible" | "hidden") {
  Object.defineProperty(document, "visibilityState", { value: state, configurable: true });
  document.dispatchEvent(new Event("visibilitychange"));
}

describe("useNow", () => {
  test("its timer stops while hidden and a return to the page renews the time and restarts it", () => {
    const realSet = globalThis.setInterval;
    const realClear = globalThis.clearInterval;
    let live = 0;
    const ids = new Set<number>();
    let next = 1;
    globalThis.setInterval = (() => {
      const id = next++;
      ids.add(id);
      live = ids.size;
      return id;
    }) as unknown as typeof setInterval;
    globalThis.clearInterval = ((id: number) => {
      ids.delete(id);
      live = ids.size;
    }) as unknown as typeof clearInterval;
    try {
      setVisibility("visible");
      const { result } = renderHook(() => useNow());
      expect(live).toBe(1);
      const before = result.current.getTime();
      act(() => setVisibility("hidden"));
      expect(live).toBe(0);
      act(() => setVisibility("visible"));
      expect(live).toBe(1);
      expect(result.current.getTime()).toBeGreaterThanOrEqual(before);
    } finally {
      globalThis.setInterval = realSet;
      globalThis.clearInterval = realClear;
      // The hook is still mounted until cleanup, so going back to visible renews its time.
      act(() => setVisibility("visible"));
    }
  });

  test("starts no timer when mounted while hidden", () => {
    const realSet = globalThis.setInterval;
    let started = 0;
    globalThis.setInterval = ((() => {
      started++;
      return 1;
    }) as unknown) as typeof setInterval;
    try {
      setVisibility("hidden");
      renderHook(() => useNow());
      expect(started).toBe(0);
    } finally {
      globalThis.setInterval = realSet;
      // The hook is still mounted until cleanup, so going back to visible renews its time.
      act(() => setVisibility("visible"));
    }
  });
});
