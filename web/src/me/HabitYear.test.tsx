import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import { mockApi, renderPage } from "@/test/page";
import { HabitYear } from "./HabitYear";

afterEach(cleanup);

test("a square a day: done, missed, not answered and still ahead; and a year back", async () => {
  const y = new Date().getFullYear();
  mockApi({
    [`/api/week/year/${y - 1}`]: { year: y - 1, first_year: y - 1, today: `${y}-01-03`, days: [] },
    [`/api/week/year/${y}`]: {
      year: y,
      first_year: y - 1,
      today: `${y}-01-03`,
      days: [
        { day: `${y}-01-01`, gym: true, healthy: false, dates: true },
        { day: `${y}-01-02`, gym: false, healthy: null, dates: false },
      ],
    },
  });
  renderPage(<HabitYear />);
  const gym = await screen.findByRole("region", { name: "Gym" });
  const marks = (r: HTMLElement) => [...r.querySelectorAll("[data-mark]")].map((e) => e.getAttribute("data-mark"));
  expect(marks(gym).slice(0, 4)).toEqual(["done", "missed", "none", "ahead"]);
  expect(marks(gym).length).toBe(new Date(Date.UTC(y, 1, 29)).getUTCMonth() === 1 ? 366 : 365);
  expect(within(gym).getByText("1 day")).toBeTruthy();
  // A day with no date is not a missed one.
  expect(marks(screen.getByRole("region", { name: "Dates" })).slice(0, 2)).toEqual(["done", "none"]);
  expect((screen.getByRole("button", { name: "Year after" }) as HTMLButtonElement).disabled).toBe(true);
  fireEvent.click(screen.getByRole("button", { name: "Year before" }));
  await waitFor(() => expect(screen.getByText(String(y - 1))).toBeTruthy());
});
