import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, within } from "@testing-library/react";

import { mockApi, renderPage } from "@/test/page";
import CalendarPage from "./CalendarPage";

afterEach(cleanup);

const kept = { day: "2026-12-12", title: "Brunch", state: "kept", cost: "₹1,200", rating: 4, href: "/joy/kept#k1" };
const next = { day: "2026-12-29", title: "Night market", state: "planned", cost: "₹800", rating: 0, href: "/joy/kept#k2" };

test("a month of dates as a grid, a day opened, the list, and what is coming up", async () => {
  mockApi({ "/api/dates/calendar/2026-12": { month: "2026-12", today: "2026-12-22", dates: [kept, next], coming: [next] } });
  renderPage(<CalendarPage />, { path: "/joy/calendar?month=2026-12", route: "/joy/calendar" });
  const grid = await screen.findByRole("group", { name: "December 2026" });
  // Only days with a date can be opened.
  expect(within(grid).getAllByRole("button").map((b) => b.getAttribute("aria-label"))).toEqual(["Sat, 12 Dec: Brunch", "Tue, 29 Dec: Night market"]);
  fireEvent.click(within(grid).getByRole("button", { name: "Sat, 12 Dec: Brunch" }));
  const day = screen.getByRole("list", { name: "Sat, 12 Dec" });
  expect(within(day).getByRole("link").getAttribute("href")).toBe("/joy/kept#k1");
  expect(within(screen.getByRole("list", { name: "Coming up" })).getByText("about ₹800")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "List" }));
  expect(within(screen.getByRole("list", { name: "This month's dates" })).getAllByRole("link").length).toBe(2);
  expect(screen.getByRole("link", { name: "Year so far" }).getAttribute("href")).toBe("/joy/year");
});

test("a week from Monday, reaching into the next month", async () => {
  const day = (month: string, dates: unknown[]) => ({ month, today: "2026-12-22", dates, coming: [] });
  const later = { ...next, day: "2027-01-02", title: "New Year walk", href: "/joy/kept#k3" };
  mockApi({ "/api/dates/calendar/2027-01": day("2027-01", [later]), "/api/dates/calendar/2026-12": day("2026-12", [kept, next]) });
  renderPage(<CalendarPage />, { path: "/joy/calendar?month=2027-01", route: "/joy/calendar" });
  fireEvent.click(await screen.findByRole("button", { name: "Week" }));
  const week = await screen.findByRole("list", { name: "The week" });
  expect(within(week).getAllByRole("link").map((a) => a.getAttribute("href"))).toEqual(["/joy/kept#k2", "/joy/kept#k3"]);
  expect(screen.getByRole("heading", { name: "28 Dec – 3 Jan" })).toBeTruthy();
});
