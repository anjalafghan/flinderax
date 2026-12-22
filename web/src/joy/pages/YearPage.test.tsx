import { afterEach, describe, expect, test } from "bun:test";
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

let after = () => {};
afterEach(() => {
  after();
  after = () => {};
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

  test("the book turns to a month, where a date can be picked up with its note", async () => {
    // Nothing moves here, so the book opens and turns at once.
    const move = Element.prototype.animate;
    Element.prototype.animate = undefined as unknown as typeof move;
    after = () => (Element.prototype.animate = move);
    const walk = { title: "Lantern walk", slip_key: "lantern walk", visit: 1, place: "Old town", kind: "local", kind_label: "Around town", tags: [], day: "4 Oct", rating: 5, href: "/joy/year/2026/10" };
    mockApi({
      "/api/dates/year/2026": year(2026, { keepsakes: [walk, { ...walk, title: "Tea", slip_key: "tea", day: "9 Mar", href: "/joy/year/2026/3" }], photos: [{ id: 7, date_id: 1, url: "/p/7", title: "Lantern walk", when: "4 Oct" }] }),
      "/api/dates/year/2026/10": { entries: [{ slip_key: "lantern walk", visit: 1, day: "4 Oct", note: "We got lost twice" }] },
    });
    renderPage(<YearPage />, atYear("2026"));

    fireEvent.click(await screen.findByRole("button", { name: "October: 1 date" }));
    fireEvent.click(await screen.findByRole("button", { name: "Lantern walk, 4 Oct. Pick it up" }));
    const held = await screen.findByRole("dialog", { name: "Lantern walk, 4 Oct" });
    await waitFor(() => expect(held.textContent).toContain("We got lost twice"));
    expect(held.textContent).toContain("4 Oct 2026, Old town");
    expect(screen.getByRole("button", { name: "Open the photo from Lantern walk" })).toBeTruthy();
    // March's date is on March's page.
    expect(screen.queryByRole("button", { name: /^Tea, 9 Mar/ })).toBeNull();
  });
});
