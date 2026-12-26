import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { renderPage } from "@/test/page";
import type { Practice, PracticeAction } from "@/services/generated";
import { MonthlyPractice } from "./Practice";

const fetchBefore = globalThis.fetch;
afterEach(() => { cleanup(); globalThis.fetch = fetchBefore; });

function serve(page: Practice) {
  const writes: PracticeAction[] = [];
  globalThis.fetch = (async (_input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === "POST") writes.push(JSON.parse(String(init.body)));
    return Response.json(page);
  }) as typeof fetch;
  return writes;
}

test("January starts with a cue and a chosen free reward", async () => {
  const writes = serve({ today: "2027-01-09", months: [], days: [] });
  renderPage(<MonthlyPractice />);
  fireEvent.click(await screen.findByRole("button", { name: "Choose a practice" }));
  fireEvent.change(screen.getByLabelText(/My free treat/), { target: { value: "Watch a film" } });
  fireEvent.click(screen.getByRole("button", { name: "Start this practice" }));
  await waitFor(() => expect(writes[0]).toMatchObject({ action: "plan", month: "2027-01", focus: "sleep", reward: "Watch a film" }));
});

test("Today welcomes a return and records a short day against the server date", async () => {
  const writes = serve({ today: "2027-01-09", months: [{ month: "2027-01", focus: "walk", cue: "After lunch", reward: "Movie", days: 1, enjoyed: 0, ready: 0, paused: false }], days: [{ day: "2027-01-04", small: false }] });
  renderPage(<MonthlyPractice brief />);
  expect(await screen.findByText(/A gap is fine/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Did the short version" }));
  await waitFor(() => expect(writes[0]).toEqual({ action: "check", day: "2027-01-09", focus: "walk", small: true }));
});
