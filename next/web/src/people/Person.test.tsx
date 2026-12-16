import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { PersonOut } from "@/services/generated";
import { renderPage } from "@/test/page";
import Person from "./Person";

const realFetch = globalThis.fetch;

const page = (over: Partial<PersonOut> = {}): PersonOut => ({
  person: {
    person_id: "p1",
    name: "Friend A",
    every_days: 30,
    last_contact_on: "2026-12-12",
    next_due_on: "2027-01-11",
    due_in_days: 26,
    status: "ok",
    archived: false,
    circle: "close",
    note: "",
  },
  dates: [],
  facts: [],
  followups: [],
  catch_ups: [
    { catch_up_id: "c1", on_day: "2026-12-12", kind: "meal", cost_paise: 125050, note: "dosa place" },
    { catch_up_id: "c2", on_day: "2026-12-01", kind: null, cost_paise: null, note: "" },
  ],
  ...over,
});

let posts: { url: string; body: unknown }[];

beforeEach(() => {
  posts = [];
  const out = page();
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = new URL(String(input), "http://x").pathname;
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)) });
      return new Response(JSON.stringify(out), { status: 200 });
    }
    if (url === "/api/people/p1") return new Response(JSON.stringify(out), { status: 200 });
    return new Response("{}", { status: 404 });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

const open = () => renderPage(<Person />, { path: "/people/p1", route: "/people/:id" });

describe("Person", () => {
  test("recent catch-ups say how, what it cost and the note", async () => {
    open();
    const list = (await screen.findByRole("region", { name: "Recent catch-ups" })) as HTMLElement;
    expect(list.textContent).toContain("Coffee or a meal");
    expect(list.textContent).toContain("₹1,250.50");
    expect(list.textContent).toContain("dosa place");
  });

  test("log a catch-up sends its kind, day, cost as typed and note; the one tap stays", async () => {
    open();
    expect(await screen.findByRole("button", { name: "Caught up" })).toBeTruthy();
    const form = screen.getByRole("form", { name: "Log a catch-up" });
    const f = within(form);
    fireEvent.change(f.getByLabelText("How"), { target: { value: "visit" } });
    fireEvent.change(f.getByLabelText("Day"), { target: { value: "2026-12-14" } });
    fireEvent.change(f.getByLabelText("Cost (₹, optional)"), { target: { value: "450" } });
    fireEvent.change(f.getByLabelText("Note (optional)"), { target: { value: "new flat" } });
    fireEvent.submit(form);
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!).toEqual({ url: "/api/people/caught-up", body: { person_id: "p1", kind: "visit", on: "2026-12-14", cost: "450", note: "new flat" } });
  });

  test("edit sends the circle and the note", async () => {
    open();
    fireEvent.change(await screen.findByLabelText("Circle"), { target: { value: "family" } });
    fireEvent.change(screen.getByLabelText("Note"), { target: { value: "Mum's side" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!).toEqual({ url: "/api/people/update", body: { person_id: "p1", name: "Friend A", every_days: 30, circle: "family", note: "Mum's side" } });
  });
});
