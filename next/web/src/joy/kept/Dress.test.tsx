import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";

import { HandMarkedDays } from "./Dress";

const realFetch = globalThis.fetch;
let posts: { url: string; body: unknown }[];

beforeEach(() => {
  posts = [];
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const day = {
  slip_id: 8,
  title: "Walk by the sea",
  kept_on: ["2026-11-02"],
  dressed: false,
  venue: "",
  area: "",
  notes: "",
  tags: "",
  url: "",
};

function serve(list: unknown[]) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)) });
      return new Response(JSON.stringify({ ok: true, filled: ["notes"], kept: [], in_jar: true }), { status: 200 });
    }
    return new Response(JSON.stringify(list), { status: 200 });
  }) as unknown as typeof fetch;
}

const wrap = () =>
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <HandMarkedDays />
    </QueryClientProvider>,
  );

describe("days marked by hand", () => {
  test("shows nothing when there are none", async () => {
    serve([]);
    const { container } = wrap();
    await act(() => new Promise((r) => setTimeout(r, 20)));
    expect(container.textContent).toBe("");
  });

  test("fills in details and can put the slip in the jar", async () => {
    serve([day]);
    wrap();
    fireEvent.click(await screen.findByRole("button", { name: "Fill in details" }));
    fireEvent.change(screen.getByLabelText("What it was like"), { target: { value: " Lovely " } });
    fireEvent.click(screen.getByLabelText("Also put it in the jar"));
    fireEvent.click(screen.getByRole("button", { name: "Save details" }));
    await waitFor(() => expect(posts).toHaveLength(1));
    expect(posts[0]!.url).toBe("/api/dates/slips/8/dress");
    expect(posts[0]!.body).toEqual({ notes: "Lovely", in_jar: true });
    expect(await screen.findByText("Saved, and it is in the jar now.")).toBeTruthy();
  });
});
