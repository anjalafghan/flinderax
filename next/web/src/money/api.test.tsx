import { afterEach, describe, expect, test } from "bun:test";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, waitFor } from "@testing-library/react";

import { useAnswer, useClearAnswer, useMovedLess, useSetBalance } from "./api";

const realFetch = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

type Write = { submit: (body: never) => void };

/** Submits one write through `hook` and says which queries it refreshed. */
async function refreshedBy(hook: () => Write): Promise<string[]> {
  globalThis.fetch = (async () => new Response("{}", { status: 200 })) as unknown as typeof fetch;
  const client = new QueryClient();
  const refreshed: string[] = [];
  const real = client.invalidateQueries.bind(client);
  client.invalidateQueries = ((f?: { queryKey?: readonly unknown[] }) => {
    refreshed.push(JSON.stringify(f?.queryKey));
    return real(f);
  }) as typeof client.invalidateQueries;
  let write: Write | null = null;
  function Probe() {
    write = hook();
    return null;
  }
  render(
    <QueryClientProvider client={client}>
      <Probe />
    </QueryClientProvider>,
  );
  act(() => write!.submit({} as never));
  await waitFor(() => expect(refreshed.length).toBeGreaterThan(0));
  return refreshed;
}

describe("Money page writes", () => {
  // I2: an answer, a clear, a balance and "I moved less" all change the wants (personal money, back
  // from envelopes, what an envelope holds), so each refreshes ["wants"] with the plan.
  for (const [name, hook] of [
    ["answer", useAnswer],
    ["clear", useClearAnswer],
    ["set balance", useSetBalance],
    ["moved less", useMovedLess],
  ] as const) {
    test(`${name} refreshes the plan, the questions, the moves and the wants`, async () => {
      const got = await refreshedBy(hook as unknown as () => Write);
      for (const key of [["plan"], ["questions"], ["moves"], ["wants"]]) expect(got).toContain(JSON.stringify(key));
    });
  }
});
