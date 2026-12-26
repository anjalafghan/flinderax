import { afterEach, beforeEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { DuplicatePair, Plan } from "@/services/generated";
import { renderPage } from "@/test/page";
import { Habits } from "@/me/Habits";
import { ToReview } from "./ToReview";

const realFetch = globalThis.fetch;
const money_in = [{ id: "m1", account_id: "hdfc", on: "2026-12-18", amount_paise: 100, text: "₹1 came into HDFC on 18 Dec. What was it?" }] as Plan["money_in"];
const pair: DuplicatePair = { key: "a|b", kind: "payment", text: "“Rent” is here twice", sides: [], remove: null };
let dates: { id: number; day: string; title: string; sealed: boolean }[];
let posts: { url: string; body: unknown }[];

beforeEach(() => {
  posts = [];
  dates = [
    { id: 7, day: "2026-12-12", title: "Brunch", sealed: false },
    { id: 8, day: "2026-12-13", title: "", sealed: true },
  ];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)) });
      dates = dates.filter((d) => !url.includes(`/${d.id}/`));
      return new Response("{}");
    }
    if (url === "/api/week/habits") return Response.json({
      outings: [], today: "2026-12-13", week: [7,8,9,10,11,12,13].map(n => "2026-12-" + String(n).padStart(2,"0")),
      habits: [{ habit_id: "a", name: "Time together", manual: [], choices: [], from_dates: true, paused: false, target: 1,
        days: dates.some(d => d.id === 7) ? [] : ["2026-12-12"] }],
    });
    const answers: Record<string, unknown> = { "/api/money/questions": [], "/api/money/duplicates": [pair], "/api/dates/pending-happened": dates, "/api/ingest/unrecognized": { count: 0, items: [], by_bank: [] } };
    // Without a jar the groups are refused: the rest is still asked.
    return url in answers ? new Response(JSON.stringify(answers[url])) : new Response("{}", { status: 404 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

test("one thing at a time with a count; Later puts it at the back and comes round again", async () => {
  renderPage(<ToReview plan={{ money_in }} />);
  // The sealed surprise is neither shown nor counted.
  expect(await screen.findByText("3 to answer")).toBeTruthy();
  const later = () => fireEvent.click(screen.getByRole("button", { name: "Later, show the next one" }));
  const asks = [];
  for (let i = 0; i < 4; i++) {
    expect(screen.getAllByRole("article").length).toBe(1);
    asks.push(screen.getByRole("article").textContent!.slice(0, 7));
    later();
  }
  expect(asks).toEqual(["₹1 came", "“Rent” ", "Brunch,", "₹1 came"]);
});

test("a link to one kind asks it first; an answered one makes way for the next", async () => {
  renderPage(<ToReview plan={{ money_in }} />, { path: "/money#happened" });
  fireEvent.click(await screen.findByRole("button", { name: "Yes, we went" }));
  expect(await screen.findByText("2 to answer")).toBeTruthy();
  expect(posts).toEqual([{ url: "/api/dates/history/7/happened", body: { happened: "1" } }]);
  await waitFor(() => expect(screen.getByRole("article").textContent).toContain("₹1 came"));
});

test("confirming an outing updates Time together without leaving Today", async () => {
  renderPage(<><ToReview plan={{ money_in }} /><Habits brief /></>, { path: "/#happened" });
  expect(await screen.findByText("0 of 1 day")).toBeTruthy();
  fireEvent.click(await screen.findByRole("button", { name: "Yes, we went" }));
  expect(await screen.findByText("1 of 1 day · Goal met")).toBeTruthy();
});
