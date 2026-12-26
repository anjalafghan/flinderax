import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { useState } from "react";
import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { ConfirmOut, DateGroup } from "@/services/generated";
import { renderPage } from "@/test/page";
import { DateGroupAsk, DoneLine, type Linked } from "./DateGroups";
import { useDateGroups } from "./api";
import { dayRange } from "./format";

/** The groups as `ToReview` asks them, with the line a confirm leaves. */
function DateGroups() {
  const [done, setDone] = useState<Linked | null>(null);
  const groups = useDateGroups().data?.groups ?? [];
  return (
    <>
      {done && <DoneLine done={done} />}
      {groups.map((g) => <DateGroupAsk key={g.first_day} g={g} onDone={setDone} />)}
    </>
  );
}

const realFetch = globalThis.fetch;

const group: DateGroup = {
  first_day: "2026-12-12",
  last_day: "2026-12-13",
  title: "A date on 12–13 Dec",
  rows: [
    { txn_id: "d1", day: "2026-12-12", merchant: "CAFE EXAMPLE", note: "DATE FOOD", source_name: "Example Bank", amount_paise: 400_000 },
    { txn_id: "d2", day: "2026-12-13", merchant: "CINEMA EXAMPLE", note: "DATE MOVIE", source_name: "Example Bank", amount_paise: 150_000 },
  ],
  card_rows: [{ txn_id: "c1", day: "2026-12-12", merchant: "DINER EXAMPLE", note: null, source_name: "Example Card", amount_paise: 100_000 }],
  dates: [],
  other_dates: [],
  total_paise: 550_000,
};

const withDate: DateGroup = {
  ...group,
  dates: [{ history_id: 5, title: "Dinner out", day: "2026-12-12", typed_cost_paise: 300_000 }],
};

type Post = { url: string; body: unknown; key: string | null };
let posts: Post[];

/** GET /api/dates/groups answers `groups` until a write lands, then nothing; a POST answers `reply`. */
function serve(groups: DateGroup[], reply: { status: number; body: unknown } = { status: 200, body: {} }) {
  let left = groups;
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      if (reply.status < 300) left = [];
      return new Response(JSON.stringify(reply.body), { status: reply.status });
    }
    if (url.startsWith("/api/dates/groups")) return new Response(JSON.stringify({ groups: left }), { status: 200 });
    return new Response("{}", { status: 200 });
  }) as unknown as typeof fetch;
}

beforeEach(() => {
  posts = [];
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const box = (name: RegExp) => screen.getByRole("checkbox", { name }) as HTMLInputElement;
const confirmed: ConfirmOut = { history_id: 7, total_paise: 550_000, linked: 2, replaced_cost_paise: null };

describe("Was this one date?", () => {
  test("asks with the total, Dates rows ticked and card rows not", async () => {
    serve([group]);
    renderPage(<DateGroups />);
    expect(await screen.findByText("2 Dates payments on 12–13 Dec, ₹5,500")).toBeTruthy();
    expect(screen.getByText("Card payments those days (cards carry no note): were any part of it?")).toBeTruthy();
    expect(box(/Cafe Example/).checked).toBe(true);
    expect(box(/Cinema Example/).checked).toBe(true);
    expect(box(/Diner Example/).checked).toBe(false);
    expect(screen.getByRole("button", { name: "Yes, one date" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Not one date" })).toBeTruthy();
  });

  test("Yes, one date makes a new date on the first day from the ticked payments", async () => {
    serve([group], { status: 200, body: confirmed });
    renderPage(<DateGroups />);
    fireEvent.click(await screen.findByRole("button", { name: "Yes, one date" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/dates/groups/confirm");
    expect(posts[0]!.body).toEqual({ txn_ids: ["d1", "d2"], title: "A date on 12–13 Dec", on: "2026-12-12" });
    expect(posts[0]!.key).toBeTruthy();
    expect(await screen.findByText("Linked 2 payments to “A date on 12–13 Dec”. Date total ₹5,500.")).toBeTruthy();
    expect(screen.getByRole("link", { name: "See it in Kept" }).getAttribute("href")).toBe("/joy/kept#k7");
  });

  test("a ticked card payment and a typed title go with it", async () => {
    serve([group], { status: 200, body: { ...confirmed, total_paise: 650_000, linked: 3 } });
    renderPage(<DateGroups />);
    fireEvent.click(await screen.findByRole("checkbox", { name: /Diner Example/ }));
    fireEvent.change(screen.getByRole("textbox", { name: "Name of the date" }), { target: { value: "Our anniversary" } });
    fireEvent.click(screen.getByRole("button", { name: "Yes, one date" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_ids: ["d1", "d2", "c1"], title: "Our anniversary", on: "2026-12-12" });
    expect(await screen.findByText("Linked 3 payments to “Our anniversary”. Date total ₹6,500.")).toBeTruthy();
  });

  test("a new date can name its place and day", async () => {
    serve([group], { status: 200, body: confirmed });
    renderPage(<DateGroups />);
    fireEvent.change(await screen.findByLabelText("Place (optional)"), { target: { value: " Bandra " } });
    fireEvent.change(screen.getByLabelText("Day it happened"), { target: { value: "2026-12-13" } });
    fireEvent.click(screen.getByRole("button", { name: "Yes, one date" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_ids: ["d1", "d2"], title: "A date on 12–13 Dec", on: "2026-12-13", place: "Bandra" });
  });

  test("an offered date takes the payments by its id and says what it replaces", async () => {
    serve([withDate], { status: 200, body: { ...confirmed, history_id: 5, replaced_cost_paise: 300_000 } });
    renderPage(<DateGroups />);
    const part = await screen.findByRole("radio", { name: /Part of “Dinner out”/ });
    expect(screen.getByText("Replaces the ₹3,000 typed for it")).toBeTruthy();
    fireEvent.click(part);
    fireEvent.click(screen.getByRole("button", { name: "Yes, one date" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ txn_ids: ["d1", "d2"], history_id: 5 });
    expect(await screen.findByText("Linked 2 payments to “Dinner out”. Date total ₹5,500.")).toBeTruthy();
    expect(screen.getByRole("link", { name: "See it in Kept" }).getAttribute("href")).toBe("/joy/kept#k5");
  });

  test("an advance can go to an existing outing on another day without making it the default", async () => {
    const stay = { history_id: 8, title: "Brunch, a terrace stay and dinner", day: "2026-12-26", typed_cost_paise: null };
    serve([{ ...group, other_dates: [stay] }], { status: 200, body: { ...confirmed, history_id: 8, total_paise: 700_000 } });
    renderPage(<DateGroups />);
    const show = await screen.findByRole("button", { name: "Show dates on other days" });
    expect(screen.queryByText(/terrace stay/)).toBeNull();
    fireEvent.click(show);
    expect((screen.getByRole("radio", { name: "A new date" }) as HTMLInputElement).checked).toBe(true);
    fireEvent.click(screen.getByRole("radio", { name: /26 Dec.*terrace stay/ }));
    fireEvent.click(screen.getByRole("button", { name: "Hide other dates" }));
    expect((screen.getByRole("radio", { name: /terrace stay/ }) as HTMLInputElement).checked).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Yes, one date" }));
    expect(await screen.findByText(/Linked 2 payments.*terrace stay.*Date total ₹7,000/)).toBeTruthy();
    expect(posts[0]!.body).toEqual({ txn_ids: ["d1", "d2"], history_id: 8 });
  });

  test("the link stays within the window when the ticked payments change", async () => {
    const edge = { history_id: 9, title: "A walk", day: "2026-12-09", typed_cost_paise: 100_000, only_for_day: group.first_day };
    serve([{ ...withDate, other_dates: [edge] }]);
    renderPage(<DateGroups />);
    fireEvent.click(await screen.findByRole("button", { name: "Show dates on other days" }));
    expect((screen.getByRole("radio", { name: /Dinner out/ }) as HTMLInputElement).checked).toBe(true);
    const walk = screen.getByRole("radio", { name: /A walk/ }) as HTMLInputElement;
    expect(walk.disabled).toBe(true);
    expect(screen.getByText("Select only payments from 12 Dec")).toBeTruthy();
    fireEvent.click(box(/Cinema/));
    expect(walk.disabled).toBe(false);
    fireEvent.click(walk);
    const yes = screen.getByRole("button", { name: "Yes, one date" }) as HTMLButtonElement;
    expect(yes.disabled).toBe(false);
    fireEvent.click(box(/Cinema/));
    expect(yes.disabled).toBe(true);
  });

  test("a hand-typed card row and its bank text: one is ticked, and ticking the other swaps them", async () => {
    const twins: DateGroup = {
      ...group,
      rows: [
        { txn_id: "h1", day: "2026-12-12", merchant: "HAND EXAMPLE", note: null, source_name: "Example Card", amount_paise: 120_000, twin_of: "t1" },
        { txn_id: "t1", day: "2026-12-12", merchant: "TEXT EXAMPLE", note: null, source_name: "Example Card", amount_paise: 120_000, twin_of: "h1" },
      ],
      card_rows: [],
      total_paise: 120_000,
    };
    serve([twins], { status: 200, body: confirmed });
    renderPage(<DateGroups />);
    expect((await screen.findAllByText("Typed by hand and sent by the bank: one payment, tick one")).length).toBe(2);
    expect(box(/Hand Example/).checked).toBe(true);
    expect(box(/Text Example/).checked).toBe(false);
    fireEvent.click(box(/Text Example/));
    expect(box(/Text Example/).checked).toBe(true);
    expect(box(/Hand Example/).checked).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Yes, one date" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect((posts[0]!.body as { txn_ids: string[] }).txn_ids).toEqual(["t1"]);
  });

  test("one payment reads as one payment", async () => {
    serve([group], { status: 200, body: { ...confirmed, total_paise: 50_000, linked: 1 } });
    renderPage(<DateGroups />);
    fireEvent.click(await screen.findByRole("button", { name: "Yes, one date" }));
    expect(await screen.findByText("Linked 1 payment to “A date on 12–13 Dec”. Date total ₹500.")).toBeTruthy();
  });

  test("Not one date skips every payment offered", async () => {
    serve([group], { status: 200, body: { skipped: 3 } });
    renderPage(<DateGroups />);
    fireEvent.click(await screen.findByRole("button", { name: "Not one date" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/dates/groups/skip");
    expect(posts[0]!.body).toEqual({ txn_ids: ["d1", "d2", "c1"] });
    expect(posts[0]!.key).toBeTruthy();
  });

  test("with nothing ticked there is nothing to confirm", async () => {
    serve([group]);
    renderPage(<DateGroups />);
    fireEvent.click(await screen.findByRole("checkbox", { name: /Cafe Example/ }));
    fireEvent.click(box(/Cinema Example/));
    expect((screen.getByRole("button", { name: "Yes, one date" }) as HTMLButtonElement).disabled).toBe(true);
  });

  test("a sealed date's refusal reads plainly, never the server's words", async () => {
    serve([withDate], { status: 403, body: { message: "sealed surprise for you" } });
    renderPage(<DateGroups />);
    fireEvent.click(await screen.findByRole("button", { name: "Yes, one date" }));
    expect(await screen.findByText("That date can't take these payments.")).toBeTruthy();
    expect(screen.queryByText(/sealed/)).toBeNull();
  });

  test("another refusal shows the server's message", async () => {
    serve([group], { status: 409, body: { message: "That payment is already part of a date." } });
    renderPage(<DateGroups />);
    fireEvent.click(await screen.findByRole("button", { name: "Yes, one date" }));
    expect(await screen.findByText("That payment is already part of a date.")).toBeTruthy();
  });

  test("nothing to ask: nothing shown", async () => {
    serve([]);
    const { container } = renderPage(<DateGroups />);
    await act(() => new Promise((r) => setTimeout(r, 20)));
    expect(container.textContent).toBe("");
  });

  test("without Dates the read fails and nothing is shown", async () => {
    globalThis.fetch = (async () => new Response(JSON.stringify({ message: "No jar yet" }), { status: 404 })) as unknown as typeof fetch;
    const { container } = renderPage(<DateGroups />);
    await act(() => new Promise((r) => setTimeout(r, 20)));
    expect(container.textContent).toBe("");
  });
});

test("a group's days read as one day, a run, or a run across a month end", () => {
  expect(dayRange("2026-12-12", "2026-12-12")).toBe("12 Dec");
  expect(dayRange("2026-12-12", "2026-12-13")).toBe("12–13 Dec");
  expect(dayRange("2026-12-31", "2027-01-01")).toBe("31 Dec – 1 Jan");
});
