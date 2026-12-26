import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { renderPage } from "@/test/page";
import type { HabitAction, HabitBoard, PersonalHabit } from "@/services/generated";
import { Habits } from "./Habits";

const fetchBefore = globalThis.fetch;
afterEach(() => { cleanup(); globalThis.fetch = fetchBefore; });

const habit: PersonalHabit = { habit_id: "one", name: "Read", target: 3, from_dates: false, paused: false, days: [], manual: [], choices: [], previous: null, conflict: null, alternatives: [], due: false,
  schedule: { preferred: 0, minimum: "", at_min: 1200, minutes: 30 } };
function serve(habits: PersonalHabit[], extra: Partial<HabitBoard> = {}) {
  const board: HabitBoard = { outings: [], hours: null, low_energy: false, today: "2026-12-16", week: [14,15,16,17,18,19,20].map(d => "2026-12-" + d), habits, ...extra };
  const actions: HabitAction[] = [];
  globalThis.fetch = (async (_input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === "POST") {
      const body: HabitAction = JSON.parse(String(init.body));
      actions.push(body);
      if (body.action === "check") board.habits = board.habits.map(h => h.habit_id === body.habit_id ? { ...h, manual: body.done ? [body.day] : [], days: body.done ? [body.day] : [] } : h);
    }
    if (String(_input) === "/api/week") return Response.json({ this: { start: "2026-12-14" },
      last: { start: "2026-12-07", end: "2026-12-13", days: [], gym_days: 0, healthy_days: 0,
        money_tracked: true, spent_paise: 20000, share_paise: 50000 } });
    return Response.json(board);
  }) as typeof fetch;
  return actions;
}

test("Me can create a named goal or explicitly link confirmed dates", async () => {
  const actions = serve([]);
  renderPage(<Habits />);
  fireEvent.click(await screen.findByRole("button", { name: "Add habit" }));
  fireEvent.change(screen.getByLabelText("Habit name"), { target: { value: "Read" } });
  fireEvent.click(screen.getByRole("button", { name: "4" }));
  fireEvent.click(screen.getByRole("button", { name: "Save habit" }));
  await waitFor(() => expect(actions[0]).toEqual({ action: "create", name: "Read", target: 4, from_dates: false }));
  await waitFor(() => expect(screen.queryByLabelText("Habit name")).toBeNull());
  fireEvent.click(screen.getByRole("button", { name: "Add habit" }));
  fireEvent.click(screen.getByLabelText("Count confirmed dates from Us"));
  fireEvent.click(screen.getByRole("button", { name: "Save habit" }));
  await waitFor(() => expect(actions[1]).toEqual({ action: "create", name: "Time together", target: 1, from_dates: true }));
});

test("Today checks in and undoes by server day, hiding paused goals and linking automatic ones", async () => {
  const actions = serve([habit, { ...habit, habit_id: "two", name: "Walk", paused: true },
    { ...habit, habit_id: "three", name: "Together", from_dates: true }]);
  renderPage(<Habits brief />);
  const read = await screen.findByRole("button", { name: "Read today" });
  expect(screen.queryByText("Walk")).toBeNull();
  expect(screen.getByRole("link", { name: "View dates in Us" }).getAttribute("href")).toBe("/joy/kept");
  expect(screen.queryByRole("button", { name: "Together today" })).toBeNull();
  fireEvent.click(read);
  await waitFor(() => expect(read.getAttribute("aria-pressed")).toBe("true"));
  expect(actions[0]).toEqual({ action: "check", habit_id: "one", day: "2026-12-16", done: true });
  fireEvent.click(read);
  await waitFor(() => expect(actions[1]).toMatchObject({ done: false }));
});

test("Me allows earlier days this week, disables future days and pauses a habit", async () => {
  const actions = serve([habit]);
  renderPage(<Habits />);
  const earlier = await screen.findByRole("button", { name: "Read on 14 Dec" });
  expect(screen.getByRole("button", { name: "Read on 17 Dec" }).hasAttribute("disabled")).toBe(true);
  fireEvent.click(earlier);
  await waitFor(() => expect(earlier.getAttribute("aria-pressed")).toBe("true"));
  fireEvent.click(screen.getByRole("button", { name: "Edit Read" }));
  fireEvent.click(screen.getByRole("button", { name: "Pause habit" }));
  await waitFor(() => expect(actions[1]).toEqual({ action: "pause", habit_id: "one", paused: true }));
});

test("a visible date conflict offers a move without checking the habit", async () => {
  const actions = serve([{ ...habit, due: true, conflict: "a date", alternatives: ["2026-12-17"] }],
    { outings: [{ id: 12, title: "Coffee", day: "2026-12-16", confirmed: false, linked: [], minutes: 60, at_min: 1200 }] });
  renderPage(<Habits brief />);
  expect(await screen.findByText("Us · Coffee")).toBeTruthy();
  expect(screen.getByText(/Overlaps a date/)).toBeTruthy();
  expect(actions).toHaveLength(0);
  fireEvent.click(screen.getByRole("button", { name: "Move to 17 Dec" }));
  await waitFor(() => expect(actions).toEqual([{ action: "choose", habit_id: "one", day: "2026-12-16", kind: "move", destination: "2026-12-17" }]));
});

test("a low-energy day offers the minimum and records partial progress", async () => {
  const actions = serve([{ ...habit, schedule: { ...habit.schedule, minimum: "One page" } }], { low_energy: true });
  renderPage(<Habits brief />);
  fireEvent.click(await screen.findByRole("button", { name: /Did the short version/ }));
  await waitFor(() => expect(actions[0]).toMatchObject({ action: "choose", kind: "small" }));
});

test("Me shows the prior target and privately links a confirmed memory by its source", async () => {
  const actions = serve([{ ...habit, previous: { name: "Reading", target: 2, paused: false, days: ["2026-12-08"] } },
    { ...habit, name: "Together", habit_id: "two", from_dates: true }],
    { outings: [{ id: 19, day: "2026-12-15", title: "Library", confirmed: true, linked: [], at_min: 900, minutes: 45 }] });
  renderPage(<Habits />);
  expect(await screen.findByText(/1 of 2 days/)).toBeTruthy();
  expect(screen.getByText(/Personal spending/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Read" }));
  await waitFor(() => expect(actions[0]).toEqual({ action: "link", habit_id: "one", day: "2026-12-15", history_id: 19, linked: true }));
});

test("work hours are opt-in and use Sunday as bit zero", async () => {
  const actions = serve([]);
  renderPage(<Habits />);
  fireEvent.click(await screen.findByText(/Work & commute/));
  expect(actions).toHaveLength(0);
  fireEvent.click(screen.getByRole("button", { name: "Save hours" }));
  await waitFor(() => expect(actions[0]).toEqual({ action: "hours", hours: { weekdays: 62, office: 0, start_min: 540, end_min: 1080, commute: 0 } }));
});

test("coming from Kept explains the opt-in without creating a goal", async () => {
  const actions = serve([]);
  renderPage(<Habits />, { path: "/me#together" });
  expect(await screen.findByText(/Choose Add habit, then Count confirmed dates/)).toBeTruthy();
  expect(actions).toEqual([]);
});

test("preferred days and the minimum version travel with the new goal", async () => {
  const actions = serve([]);
  renderPage(<Habits />);
  fireEvent.click(await screen.findByRole("button", { name: "Add habit" }));
  fireEvent.change(screen.getByLabelText("Habit name"), { target: { value: "Read" } });
  fireEvent.click(screen.getByText("Preferred days & short version"));
  fireEvent.click(screen.getByRole("button", { name: "Wed" }));
  fireEvent.change(screen.getByLabelText("Short version"), { target: { value: "One page" } });
  fireEvent.click(screen.getByRole("button", { name: "Save habit" }));
  await waitFor(() => expect(actions[0]).toMatchObject({ schedule: { preferred: 8, minimum: "One page", at_min: 1200, minutes: 30 } }));
});

test("clearing the minutes and then the days still saves a habit for any day", async () => {
  const actions = serve([]);
  renderPage(<Habits />);
  fireEvent.click(await screen.findByRole("button", { name: "Add habit" }));
  fireEvent.change(screen.getByLabelText("Habit name"), { target: { value: "Read" } });
  fireEvent.click(screen.getByText("Preferred days & short version"));
  fireEvent.click(screen.getByRole("button", { name: "Wed" }));
  fireEvent.change(screen.getByLabelText("Minutes"), { target: { value: "" } });
  fireEvent.click(screen.getByRole("button", { name: "Wed" }));
  fireEvent.click(screen.getByRole("button", { name: "Save habit" }));
  await waitFor(() => expect(actions[0]).toMatchObject({ schedule: { preferred: 0, minutes: 30 } }));
});

test("a check-in keeps the button in reach while it saves, and a second tap sends nothing", async () => {
  const actions = serve([habit]);
  renderPage(<Habits brief />);
  const read = await screen.findByRole("button", { name: "Read today" });
  const answer = globalThis.fetch;
  let land = () => {};
  const landed = new Promise<void>(r => { land = r; });
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const r = await answer(input, init);
    if (init?.method === "POST") await landed;
    return r;
  }) as typeof fetch;
  fireEvent.click(read);
  fireEvent.click(read);
  await waitFor(() => expect(actions).toHaveLength(1));
  await new Promise(r => setTimeout(r, 20));
  expect(read.hasAttribute("disabled")).toBe(false);
  fireEvent.click(read);
  land();
  await waitFor(() => expect(read.getAttribute("aria-pressed")).toBe("true"));
  expect(actions).toHaveLength(1);
});
