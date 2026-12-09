import { describe, expect, test } from "bun:test";
import { fireEvent, screen, waitFor } from "@testing-library/react";

import { failWith, mockApi, pending, renderPage } from "@/test/page";
import type { YearView } from "../year/api";
import YearPage from "./YearPage";

// Synthetic data only.
const NAMES = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

const year = (y: number, over: Partial<YearView> = {}): YearView => {
  const counts = [0, 0, 1, 0, 0, 0, 0, 0, 0, 2, 0, 0];
  return {
    me_name: "A",
    year: y,
    years: [2026, 2025],
    dates: 3,
    to_come: 1,
    sealed_mine: 0,
    months: NAMES.map((name, i) => ({
      letter: name[0]!,
      name,
      n: counts[i]!,
      pct: counts[i] === 2 ? 100 : counts[i]! * 50,
    })),
    busiest: "October",
    vibe_label: "",
    tags: [],
    best: null,
    avg_rating: "",
    rated: 0,
    streak_weeks: 0,
    money: null,
    cabs: "",
    photos: [],
    keepsakes: [],
    busiest_n: 2,
    tally: [3],
    tally_more: 0,
    kinds: [],
    best_kind: "",
    rating_line: "",
    rating_rows: [],
    jar_slips: [],
    month_blots: [],
    year_total: "",
    budget_note: "",
    share: {
      year: y,
      dates: 3,
      months: counts,
      vibe: "",
      tags: [],
      best_title: "",
      best_rating: 0,
      best_more: 0,
      vibe_key: "",
      avg_rating: "",
      streak_weeks: 0,
      places: [],
      spent: "",
      photos: [],
    },
    ...over,
  };
};

const atYear = (y: string) => ({
  path: `/joy/year/${y}`,
  route: "/joy/year/:y",
});

describe("YearPage", () => {
  test("shows the year from the server: how many dates, what is still to come, and each month", async () => {
    mockApi({ "/api/dates/year/2026": year(2026) });
    renderPage(<YearPage />, atYear("2026"));

    const title = await screen.findByRole("heading", { level: 1 });
    expect(title.textContent).toContain("3");
    expect(title.textContent).toContain("dates kept");
    expect(screen.getByText(/1 more on the calendar, still to come/)).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Our October" })).toBeTruthy();
    // A month with dates opens its own page; an empty one is just named.
    expect(
      screen.getByRole("link", { name: /October: 2 dates/ }).getAttribute("href"),
    ).toBe("/joy/year/2026/10");
    expect(screen.getByRole("link", { name: /March: 1 date$/ })).toBeTruthy();
    expect(screen.getByText("January: no dates")).toBeTruthy();
    expect(screen.getByRole("img", { name: "3 dates kept in 2026" })).toBeTruthy();
  });

  test("another year is a tap away, and loads that year", async () => {
    const api = mockApi({
      "/api/dates/year/2026": year(2026),
      "/api/dates/year/2025": year(2025, { dates: 0, to_come: 0, years: [2026, 2025] }),
    });
    renderPage(<YearPage />, atYear("2026"));

    const nav = await screen.findByRole("navigation", { name: "Other years" });
    expect(nav.querySelector('[aria-current="page"]')?.textContent).toBe("2026");
    fireEvent.click(screen.getByRole("link", { name: "2025" }));

    expect(
      await screen.findByRole("heading", { name: "Our 2025" }),
    ).toBeTruthy();
    expect(screen.getByRole("heading", { name: "This page is still blank" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "Draw a slip" }).getAttribute("href")).toBe("/joy");
    expect(api.requested).toContain("/api/dates/year/2025");
  });

  test("a year before the first slip points to where the story starts", async () => {
    mockApi({
      "/api/dates/year/2024": year(2024, { dates: 0, to_come: 0, years: [2026, 2025] }),
    });
    renderPage(<YearPage />, atYear("2024"));
    const before = await screen.findByRole("heading", { name: "Before the jar" });
    const story = before.closest("section")!;
    expect(story.textContent).toContain("Our story starts in 2025");
    expect(story.querySelector("a")?.getAttribute("href")).toBe("/joy/year/2025");
  });

  test("says it is opening while the year loads", () => {
    mockApi({ "/api/dates/year/2026": pending });
    renderPage(<YearPage />, atYear("2026"));
    expect(screen.getByRole("status").textContent).toContain("Opening our year");
  });

  test("a failed load says why and can be tried again", async () => {
    const api = mockApi({
      "/api/dates/year/2026": failWith(500, { message: "The jar is stuck." }),
    });
    renderPage(<YearPage />, atYear("2026"));
    expect(await screen.findByRole("alert")).toBeTruthy();
    const before = api.requested.length;
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(api.requested.length).toBeGreaterThan(before));
    expect(await screen.findByRole("alert")).toBeTruthy();
  });
});
