import { describe, expect, test } from "bun:test";

import { queryClient } from "./queryClient";

describe("the query client's defaults", () => {
  test("data is fresh for 30 s, and refetched on focus and on reconnect", () => {
    const q = queryClient.getDefaultOptions().queries;
    expect(q?.staleTime).toBe(30_000);
    expect(q?.refetchOnWindowFocus).toBe(true);
    expect(q?.refetchOnReconnect).toBe(true);
  });
});
