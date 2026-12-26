import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { TreatsOut } from "@/services/generated";
import { renderPage } from "@/test/page";
import { Treats } from "./Treats";

const realFetch = globalThis.fetch;
type Post = { url: string; body: Record<string, unknown> };

const treats: TreatsOut = {
  available_paise: 25_000, shortfall_paise: 0, filled_paise: 100_000, earned_percent: 25, starts_on: null, next_period: "2027-01-01",
  jar: {
    on: true,
    budget_paise: 100_000,
    line_paise: 100_000,
    balance_paise: 100_000,
    unlocked_paise: 25_000,
    locked_paise: 75_000,
    cap_paise: 300_000,
    good_weeks_this_period: 1,
    sweeps_due: [],
    proposal: { paise: 230_000, from_label: "January money", text: "Your safety net is full. Make treats ₹2,300 a month from January money? That's 5% of what you saved and invested last month." },
    how: { terms: [{ label: "Put in", paise: 100_000 }], result_paise: 100_000, result_label: "In the jar" },
  },
  treats: [
    { id: "t1", name: "Treat A", kind: "money", cost_paise: 25_000, unlock_weeks: null, unlock_jar_paise: null, state: "unlocked", last_enjoyed: null },
    { id: "t3", name: "Treat C", kind: "free", cost_paise: null, unlock_weeks: null, unlock_jar_paise: 50_000, state: { locked: "₹500 in the jar" }, last_enjoyed: null },
    { id: "t4", name: "Treat D", kind: "money", cost_paise: 25_050, unlock_weeks: null, unlock_jar_paise: null, state: { locked: "₹250.50 more in the jar" }, last_enjoyed: null },
    { id: "t2", name: "Treat B", kind: "money", cost_paise: 50_000, unlock_weeks: null, unlock_jar_paise: null, state: { locked: "₹250 more in the jar" }, last_enjoyed: null },
  ],
  open: [],
};

function serve(posts: Post[]) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = new URL(String(input instanceof Request ? input.url : input), "http://x").pathname;
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)) });
      return new Response(JSON.stringify(treats), { status: 200 });
    }
    if (url === "/api/week/practice") return new Response(JSON.stringify({today:"2026-12-24", months:[], days:[]}));
    if (url === "/api/treats") return new Response(JSON.stringify(treats), { status: 200 });
    return new Response("{}", { status: 404 });
  }) as unknown as typeof fetch;
}

afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("Treats", () => {
  test("a locked treat shows why and can't be enjoyed", async () => {
    serve([]);
    renderPage(<Treats />);
    const b = await screen.findByRole("listitem", { name: "Treat B" });
    expect(b.textContent).toContain("₹250 more in the jar");
    expect(b.querySelector("button[data-enjoy]")).toBeNull();
    expect(screen.getAllByRole("button", { name: "Enjoy it" }).length).toBe(1);
  });

  test("enjoying sends the unlocked money it read", async () => {
    const posts: Post[] = [];
    serve(posts);
    renderPage(<Treats />);
    fireEvent.click(await screen.findByRole("button", { name: "Enjoy it" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toEqual({ url: "/api/treats/enjoy", body: { treat_id: "t1", expect_unlocked_paise: 25_000 } });
  });

  test("the jar can be turned off, and started when it is off", async () => {
    const posts: Post[] = [];
    serve(posts);
    renderPage(<Treats />);
    fireEvent.click(await screen.findByRole("button", { name: "Turn it off" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toEqual({ url: "/api/treats/settings", body: { on: false } });
    cleanup();
    treats.jar.on = false;
    try {
      renderPage(<Treats />);
      fireEvent.click(await screen.findByRole("button", { name: "Start the treat jar" }));
      await waitFor(() => expect(posts.length).toBe(2));
      expect(posts[1]).toEqual({ url: "/api/treats/settings", body: { on: true } });
    } finally {
      treats.jar.on = true;
    }
  });

  test("Approve sends the proposal's figure", async () => {
    const posts: Post[] = [];
    serve(posts);
    renderPage(<Treats />);
    fireEvent.click(await screen.findByRole("button", { name: "Approve" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toEqual({ url: "/api/treats/budget", body: { answer: "approve", paise: 230_000 } });
  });

  test("editing pre-fills the cost in rupees without float money", async () => {
    serve([]);
    renderPage(<Treats />);
    const d = await screen.findByRole("listitem", { name: "Treat D" });
    fireEvent.click(within(d).getByRole("button", { name: /Treat D/ }));
    expect((within(screen.getByRole("dialog")).getByLabelText("Cost in rupees") as HTMLInputElement).value).toBe("250.5");
  });

  test("saving a free treat keeps the jar money it waits for", async () => {
    const posts: Post[] = [];
    serve(posts);
    renderPage(<Treats />);
    const c = await screen.findByRole("listitem", { name: "Treat C" });
    fireEvent.click(within(c).getByRole("button", { name: /Treat C/ }));
    expect((within(screen.getByRole("dialog")).getByLabelText(/^Rupees in the jar it waits for/) as HTMLInputElement).value).toBe("500");
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toEqual({ url: "/api/treats/update", body: { treat_id: "t3", name: "Treat C", kind: "free", unlock_jar: "500" } });
  });
});
