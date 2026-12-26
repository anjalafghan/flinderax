import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { DayView, WeekOut, WeekView } from "@/services/generated";
import { renderPage } from "@/test/page";
import { Week } from "./Week";

const realFetch = globalThis.fetch;
type Post = { url: string; body: unknown; key: string | null };

const day = (d: string, over: Partial<DayView> = {}): DayView => ({ day: d, gym: null, healthy: null, can_change: true, eating_out: false, ...over });
const view = (start: string, days: DayView[], over: Partial<WeekView> = {}): WeekView => ({
  start,
  end: days[days.length - 1]?.day ?? start,
  days,
  gym_days: 0,
  healthy_days: 0,
  spent_paise: 120_000,
  share_paise: 450_000,
  money_tracked: true,
  within_means: true,
  met: 1,
  good: false,
  decided: false,
  ...over,
});
const week: WeekOut = {
  // 14 Dec 2026 is a Monday.
  this: view("2026-12-14", [day("2026-12-14"), day("2026-12-15"), day("2026-12-16", { can_change: false })]),
  last: view("2026-12-07", [day("2026-12-07", { gym: true })], { decided: true }),
  run: 1,
  best_run: 3,
  food: [{ day: "2026-12-15", text: "Was Tuesday healthy?", orders: 2 }],
  cap: null,
  ended: "2 of 3 this week, nearly there. Next week, the gym makes it a good one.",
  gym_target: 3,
  healthy_target: 5,
};

function serve(posts: Post[]) {
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = new URL(String(input instanceof Request ? input.url : input), "http://x").pathname;
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response(JSON.stringify(week), { status: 200 });
    }
    if (url === "/api/week") return new Response(JSON.stringify(week), { status: 200 });
    if (url === "/api/week/settings") return new Response(JSON.stringify({ gym_days: 3, healthy_days: 5, eating_out_cap_paise: 400_000 }), { status: 200 });
    return new Response("{}", { status: 404 });
  }) as unknown as typeof fetch;
}

afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("This week", () => {
  test("tapping Gym on Tuesday ticks it once, with a key", async () => {
    const posts: Post[] = [];
    serve(posts);
    renderPage(<Week />);
    fireEvent.click(await screen.findByRole("button", { name: "Gym on Tuesday" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toMatchObject({ url: "/api/week/tick", body: { day: "2026-12-15", habit: "gym", done: true } });
    expect(posts[0].key).toBeTruthy();
  });

  test("a day that can't change is not a button", async () => {
    serve([]);
    renderPage(<Week />);
    expect(await screen.findByRole("button", { name: "Gym on Tuesday" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Gym on Wednesday" })).toBeNull();
    expect(screen.getByText(week.ended!)).toBeTruthy();
  });

  test("the food question's No answers not healthy", async () => {
    const posts: Post[] = [];
    serve(posts);
    renderPage(<Week />);
    expect(await screen.findByText("Was Tuesday healthy?")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "No" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toMatchObject({ url: "/api/week/food", body: { day: "2026-12-15", healthy: false } });
  });

  test("the targets and the eating-out limit are edited in one form, the limit as typed", async () => {
    const posts: Post[] = [];
    serve(posts);
    renderPage(<Week />);
    fireEvent.click(await screen.findByRole("button", { name: "Change targets" }));
    const form = await screen.findByRole("form", { name: "Weekly targets" });
    const limit = (await screen.findByLabelText("Eating out a month (₹)")) as HTMLInputElement;
    await waitFor(() => expect(limit.value).toBe("4000"));
    fireEvent.change(screen.getByLabelText("Gym days a week"), { target: { value: "4" } });
    fireEvent.change(screen.getByLabelText("Healthy days a week"), { target: { value: "6" } });
    fireEvent.change(limit, { target: { value: "3,500" } });
    fireEvent.submit(form);
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]).toMatchObject({ url: "/api/week/targets", body: { gym_days: 4, healthy_days: 6, eating_out_cap: "3,500" } });
  });
});
