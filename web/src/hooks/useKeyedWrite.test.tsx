import { afterEach, expect, test } from "bun:test";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, waitFor } from "@testing-library/react";

import { useKeyedWrite } from "./useKeyedWrite";

afterEach(cleanup);

type Write = ReturnType<typeof useKeyedWrite<unknown, string>>;

/** The hook over `run`, with the keys it was given. */
function open(run: () => Promise<string>, lost?: string) {
  const keys: string[] = [];
  const now = { current: null as unknown as Write };
  function Probe() {
    now.current = useKeyedWrite<unknown, string>((_, key) => (keys.push(key), run()), { refresh: async () => {}, lost });
    return null;
  }
  render(
    <QueryClientProvider client={new QueryClient()}>
      <Probe />
    </QueryClientProvider>,
  );
  const tap = (body: unknown) => act(async () => void (await now.current.send(body)?.catch(() => {})));
  return { keys, now, tap };
}

test("the same thing sent again after a failure carries the same key; after a success, a new one", async () => {
  let fail = true;
  const { keys, tap } = open(async () => {
    if (fail) throw new Error("refused");
    return "ok";
  });
  await tap({ amount: "5,000" });
  fail = false;
  await tap({ amount: "5,000" });
  await tap({ amount: "5,000" });
  expect(keys[1]).toBe(keys[0]!);
  expect(keys[2]).not.toBe(keys[1]!);
});

test("something different gets its own key, and so does the first thing after it", async () => {
  const { keys, tap } = open(async () => {
    throw new Error("refused");
  });
  await tap({ on: true });
  await tap({ on: false });
  await tap({ on: true });
  expect(new Set(keys).size).toBe(3);
});

test("two taps at once send one request; a different thing still goes", async () => {
  const answers: ((s: string) => void)[] = [];
  const { keys, now } = open(() => new Promise((r) => answers.push(r)));
  await act(async () => {
    void now.current.send({ day: 1 });
    expect(now.current.send({ day: 1 })).toBeNull();
    void now.current.send({ day: 2 });
  });
  expect(keys).toHaveLength(2);
  await act(async () => answers.forEach((a) => a("ok")));
});

test("no answer: tried three times under one key, then said in plain words", async () => {
  const { keys, now, tap } = open(async () => {
    throw new TypeError("Failed to fetch");
  });
  await tap({ amount: "120" });
  expect(keys).toHaveLength(3);
  expect(new Set(keys).size).toBe(1);
  await waitFor(() => expect(now.current.error?.message).toStartWith("No signal."));
});

test("a secret's save is sent once per tap, each under a new key", async () => {
  const { keys, now, tap } = open(async () => {
    throw new TypeError("Failed to fetch");
  }, "Check the list.");
  await tap({ name: "A" });
  await tap({ name: "A" });
  expect(new Set(keys).size).toBe(2);
  await waitFor(() => expect(now.current.error?.message).toBe("Check the list."));
});

test("two files are two things, though they read alike", async () => {
  const { keys, tap } = open(async () => {
    throw new Error("refused");
  });
  await tap({ body: new FormData() });
  await tap({ body: new FormData() });
  expect(new Set(keys).size).toBe(2);
});
