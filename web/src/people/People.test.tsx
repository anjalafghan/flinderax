import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";

import type { PeopleOut, PersonRow } from "@/services/generated";
import { renderPage } from "@/test/page";
import People from "./People";

const realFetch = globalThis.fetch;

const row = (over: Partial<PersonRow> = {}): PersonRow => ({
  person_id: "p1",
  name: "Friend A",
  every_days: 30,
  last_contact_on: "2026-11-10",
  next_due_on: "2026-12-10",
  due_in_days: -6,
  status: "overdue",
  archived: false,
  circle: "other",
  note: "",
  ...over,
});

const list = (people: PersonRow[]): PeopleOut => ({
  people,
  upcoming: [],
  nudges: [],
  nudge: null,
  counts: { catch_ups_due: 0, followups_due: 0, dates_soon: 0 },
});

type Post = { url: string; body: unknown; key: string | null };
let posts: Post[];

/** The list answers `now`; a caught-up tap moves it to `after`. */
function serve(now: PeopleOut, after: PeopleOut) {
  let current = now;
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = new URL(String(input), "http://x").pathname;
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      current = after;
      return new Response(JSON.stringify(after), { status: 200 });
    }
    if (url === "/api/people") return new Response(JSON.stringify(current), { status: 200 });
    return new Response("{}", { status: 404 });
  }) as unknown as typeof fetch;
}

beforeEach(() => {
  posts = [];
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("People", () => {
  test("Caught up posts the person with an Idempotency-Key and the chip comes from the server", async () => {
    serve(list([row()]), list([row({ status: "ok", due_in_days: 30, last_contact_on: "2026-12-16", next_due_on: "2027-01-15" })]));
    renderPage(<People />);
    const person = (await screen.findByText("Friend A")).closest("li") as HTMLElement;
    expect(person.textContent).toContain("overdue by 6 days");
    fireEvent.click(screen.getByRole("button", { name: "Caught up with Friend A" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/people/caught-up");
    expect(posts[0]!.body).toEqual({ person_id: "p1" });
    expect(posts[0]!.key).toBeTruthy();
    await waitFor(() => expect((screen.getByText("Friend A").closest("li") as HTMLElement).textContent).toContain("due in 30 days"));
  });

  test("a person with no cadence has no chip; the nudges sit on top", async () => {
    const out = list([row({ every_days: null, due_in_days: null, status: null, next_due_on: null })]);
    out.nudges = [{ kind: "followup", person_id: "p1", text: "Follow up with Friend A: send the photos" }];
    serve(out, out);
    renderPage(<People />);
    expect(await screen.findByText("Follow up with Friend A: send the photos")).toBeTruthy();
    expect(screen.queryByText(/due in|overdue by|due today/)).toBeNull();
  });

  test("people are grouped by circle, in a fixed order, empty circles left out", async () => {
    const out = list([
      row({ person_id: "p1", name: "Friend W", circle: "work" }),
      row({ person_id: "p2", name: "Friend F", circle: "family", note: "Mum's side" }),
      row({ person_id: "p3", name: "Friend O", circle: "other" }),
    ]);
    serve(out, out);
    renderPage(<People />);
    await screen.findByText("Friend W");
    const heads = screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent);
    expect(heads.filter((h) => ["Family", "Close friends", "Friends", "Work", "Other"].includes(h ?? ""))).toEqual(["Family", "Work", "Other"]);
    const family = screen.getByRole("region", { name: "Family" });
    expect(family.textContent).toContain("Friend F");
    expect(family.textContent).toContain("Mum's side");
    expect(family.textContent).not.toContain("Friend W");
  });

  test("Add person sends the circle", async () => {
    const out = list([]);
    serve(out, out);
    renderPage(<People />);
    fireEvent.click(await screen.findByRole("button", { name: "Add a person" }));
    fireEvent.change(await screen.findByLabelText("Name"), { target: { value: "Friend N" } });
    fireEvent.change(screen.getByLabelText("Circle"), { target: { value: "friend" } });
    fireEvent.click(screen.getByRole("button", { name: "Add person" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ name: "Friend N", every_days: null, circle: "friend" });
  });

  test("Add person sends a note when one is typed", async () => {
    const out = list([]);
    serve(out, out);
    renderPage(<People />);
    fireEvent.click(await screen.findByRole("button", { name: "Add a person" }));
    fireEvent.change(await screen.findByLabelText("Name"), { target: { value: "Friend N" } });
    fireEvent.change(screen.getByLabelText("Note (optional)"), { target: { value: "Met at the wedding" } });
    fireEvent.click(screen.getByRole("button", { name: "Add person" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body).toEqual({ name: "Friend N", every_days: null, circle: "other", note: "Met at the wedding" });
  });

  test("Coming up lists the dates ahead from the server", async () => {
    const out = list([row()]);
    out.upcoming = [{ date_id: "d1", person_id: "p1", name: "Friend A", kind: "birthday", label: "", month: 12, day: 20, year: 1990, remind_days: 7, next_on: "2026-12-20", days_away: 4, turns: 36 }];
    serve(out, out);
    renderPage(<People />);
    const sec = await screen.findByRole("region", { name: "Coming up" });
    expect(sec.textContent).toContain("Friend A · birthday (turns 36)");
    expect(sec.textContent).toContain("20 Dec · in 4 days");
  });
});
