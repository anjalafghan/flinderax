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
});
