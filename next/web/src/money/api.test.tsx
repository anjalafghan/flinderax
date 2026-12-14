import { afterEach, describe, expect, test } from "bun:test";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, waitFor } from "@testing-library/react";

import { useAnswer, useClearAnswer, useConfirmGroup, useMovedLess, useSetBalance, useSkipGroup, useStatementUpload } from "./api";
import { useBought } from "./wants/api";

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

  // A statement can file payments as Dates, and a confirm or a skip answers them: each refreshes the
  // groups; a confirm also changes Kept and the jar's budget.
  test("a confirm refreshes the groups and the Dates pages with the plan", async () => {
    const got = await refreshedBy(useConfirmGroup as unknown as () => Write);
    for (const key of [["plan"], ["dates", "groups"], ["joy"]]) expect(got).toContain(JSON.stringify(key));
  });
  test("a skip and a statement refresh the groups with the plan", async () => {
    for (const hook of [useSkipGroup, useStatementUpload]) {
      const got = await refreshedBy(hook as unknown as () => Write);
      for (const key of [["plan"], ["questions"], ["moves"], ["wants"], ["dates", "groups"]]) expect(got).toContain(JSON.stringify(key));
    }
  });

  // A statement can file payments as Dates (the jar's budget and Kept read them).
  test("a statement refreshes the Dates pages", async () => {
    const got = await refreshedBy(useStatementUpload as unknown as () => Write);
    expect(got).toContain(JSON.stringify(["joy"]));
  });

  // "Was this one date?" says what it linked after the refresh has removed the asking card; a want's
  // "Bought" (or any envelope action) shows what it did after its sheet has closed.
  for (const [name, hook] of [
    ["skip", useSkipGroup],
    ["want", useBought],
  ] as const)
  test(`a ${name} write's onSuccess still runs when its component is gone`, async () => {
    let answer: ((r: Response) => void) | null = null;
    globalThis.fetch = (() => new Promise<Response>((r) => (answer = r))) as unknown as typeof fetch;
    const client = new QueryClient();
    let write: { submit: (body: unknown, onSuccess?: (d: unknown) => void) => void } | null = null;
    function Probe() {
      write = hook() as unknown as typeof write;
      return null;
    }
    const view = render(
      <QueryClientProvider client={client}>
        <Probe />
      </QueryClientProvider>,
    );
    let got: unknown = null;
    act(() => write!.submit({ txn_ids: ["a"] }, (d) => (got = d)));
    await waitFor(() => expect(answer).not.toBeNull());
    view.unmount();
    answer!(new Response(JSON.stringify({ skipped: 1 }), { status: 200 }));
    await waitFor(() => expect(got).toEqual({ skipped: 1 }));
  });
});
