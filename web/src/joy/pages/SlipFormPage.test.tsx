import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, test } from "bun:test";
import { act, configure, fireEvent, getConfig, screen, waitFor } from "@testing-library/react";
import { Route, Routes } from "react-router-dom";

import { renderPage } from "@/test/page";
import type { FormView } from "../api";
import SlipFormPage from "./SlipFormPage";

// Synthetic data only.
const opt = (value: string, label: string, selected = false) => ({
  value,
  label,
  selected,
});

const blankForm = (over: Partial<FormView> = {}): FormView => ({
  id: null,
  title: "",
  notes: "",
  est_cost: "",
  venue: "",
  area: "",
  location: "",
  tags: "",
  currency: "₹",
  couple: "A & B",
  error: "",
  settings: [opt("local", "Nearby", true), opt("home", "At home")],
  durations: [opt("short", "A couple of hours", true), opt("day", "A whole day")],
  energies: [opt("low", "Low"), opt("med", "Medium", true), opt("high", "High")],
  people: [opt("me", "Me", true), opt("partner", "Partner")],
  pair_opts: [],
  me_name: "Me",
  closed_opts: [opt("mon", "Mon"), opt("tue", "Tue")],
  season_from_opts: [],
  season_to_opts: [],
  hours: "",
  hours_today: "",
  best_times: [],
  minutes: "",
  bookings: [],
  book_ahead_days: "",
  covers: [],
  cover_unknown: true,
  bring: "",
  station: "",
  station_walk_min: "",
  url: "",
  details_open: false,
  ...over,
});

type Call = { method: string; url: string; body?: unknown; key: string | null };
let calls: Call[];
/** What a POST to the slips endpoint answers. */
let onSave: (body: Record<string, unknown>) => Response;
let form: FormView;
const realFetch = globalThis.fetch;

const json = (data: unknown, status = 200) =>
  new Response(JSON.stringify(data), { status });

beforeEach(() => {
  localStorage.setItem("token", "s_test");
  calls = [];
  form = blankForm();
  onSave = () => json({ ok: true, to: "/joy/slips" });
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    const method = init?.method ?? "GET";
    const body = init?.body ? JSON.parse(String(init.body)) : undefined;
    calls.push({
      method,
      url,
      body,
      key: new Headers(init?.headers).get("idempotency-key"),
    });
    if (method === "GET" && /\/api\/dates\/slips\/(new|\d+)$/.test(url))
      return json(form);
    if (method === "POST" && /\/api\/dates\/slips(\/\d+)?$/.test(url))
      return onSave(body as Record<string, unknown>);
    return json({}, 404);
  }) as unknown as typeof fetch;
});
afterEach(() => {
  globalThis.fetch = realFetch;
  localStorage.clear();
});

const saves = () => calls.filter((c) => c.method === "POST");

/** Sends the form. The page plays its 360 ms fold before it saves, on the real clock: faking
 * timers here once hung the whole web suite for three minutes under the release's load (21 Dec;
 * Bun's own per-test timeout never fired), so the waits below simply give the fold room. */
function fold(send: () => void) {
  send();
}

// The fold takes 360 ms before anything is sent: give every wait in this file room beyond it,
// even on a machine busy with the rest of the checks, then put the shared setting back.
const shared = getConfig().asyncUtilTimeout;
beforeAll(() => configure({ asyncUtilTimeout: 4000 }));
afterAll(() => configure({ asyncUtilTimeout: shared }));

function view(path = "/joy/slips/new") {
  return renderPage(
    <Routes>
      <Route path="/joy/slips/new" element={<SlipFormPage />} />
      <Route path="/joy/slips/:id" element={<SlipFormPage />} />
      <Route path="/joy/slips" element={<p>All the slips</p>} />
    </Routes>,
    { path },
  );
}

describe("SlipFormPage: writing a slip", () => {
  test("a new slip posts the tidied title, the cost and the chosen chips, then goes to the slips", async () => {
    view();
    const title = await screen.findByLabelText("The idea");
    fireEvent.change(title, { target: { value: "  Sunset   at the pier " } });
    fireEvent.change(screen.getByLabelText("Cost for both of us"), {
      target: { value: "800" },
    });
    fireEvent.click(screen.getByLabelText("At home"));
    fireEvent.click(screen.getByLabelText("High"));
    fireEvent.click(screen.getByLabelText("Tue"));
    fireEvent.change(screen.getByLabelText("Vibes"), {
      target: { value: " romantic, chill " },
    });
    fold(() =>
      fireEvent.click(screen.getByRole("button", { name: /fold it into the jar/i })),
    );

    expect(await screen.findByText("All the slips")).toBeTruthy();
    expect(saves()).toHaveLength(1);
    const sent = saves()[0]!;
    expect(sent.url).toBe("/api/dates/slips");
    // A new slip may be queued offline, so it carries a once-only key.
    expect(sent.key).toBeTruthy();
    expect(sent.body).toMatchObject({
      title: "Sunset at the pier",
      est_cost: "800",
      setting: "home",
      duration: "short",
      energy: "high",
      closed: ["tue"],
      tags: "romantic, chill",
      added_by: "me",
      pairs: [],
    });
  });

  test("editing posts to that slip's own address", async () => {
    form = blankForm({ id: 3, title: "Pottery class", est_cost: "1500" });
    view("/joy/slips/3");
    expect(await screen.findByDisplayValue("Pottery class")).toBeTruthy();
    fold(() => fireEvent.click(screen.getByRole("button", { name: /save the slip/i })));
    await waitFor(() => expect(saves()).toHaveLength(1));
    expect(saves()[0]!.url).toBe("/api/dates/slips/3");
    expect(saves()[0]!.body).toMatchObject({
      title: "Pottery class",
      est_cost: "1500",
    });
  });
});

describe("SlipFormPage: what it refuses", () => {
  test("an empty title is required by the form itself", async () => {
    view();
    const title = await screen.findByLabelText("The idea");
    expect(title).toBeRequired();
    expect((title as HTMLTextAreaElement).checkValidity()).toBe(false);
    fireEvent.change(title, { target: { value: "Picnic" } });
    expect((title as HTMLTextAreaElement).checkValidity()).toBe(true);
  });

  test("an empty title the server refuses is shown, and the title is marked and focused", async () => {
    onSave = () =>
      json(blankForm({ error: "Give the slip a name." }), 422);
    view();
    await screen.findByLabelText("The idea");
    fold(() =>
      fireEvent.submit(screen.getByRole("button", { name: /fold it into the jar/i }).closest("form")!),
    );

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Give the slip a name.");
    const title = screen.getByLabelText("The idea");
    expect(title).toHaveAttribute("aria-invalid", "true");
    await waitFor(() => expect(document.activeElement).toBe(title));
    // Still on the form: nothing was saved.
    expect(screen.queryByText("All the slips")).toBeNull();
  });

  test("a negative cost is stopped by the form before anything is sent", async () => {
    view();
    fireEvent.change(await screen.findByLabelText("The idea"), {
      target: { value: "Stargazing" },
    });
    const cost = screen.getByLabelText("Cost for both of us") as HTMLInputElement;
    fireEvent.change(cost, { target: { value: "-5" } });
    expect(cost.checkValidity()).toBe(false);
    fold(() =>
      fireEvent.click(screen.getByRole("button", { name: /fold it into the jar/i })),
    );
    // Past the 360 ms fold: a save the form let through would have been sent by now.
    await act(() => new Promise((r) => setTimeout(r, 500)));
    expect(saves()).toHaveLength(0);
    fireEvent.change(cost, { target: { value: "0" } });
    expect(cost.checkValidity()).toBe(true);
  });

  test("a cost the server can't read marks the cost field, and keeps what was typed", async () => {
    onSave = (body) =>
      json(
        blankForm({
          title: String(body.title),
          est_cost: String(body.est_cost),
          error: "The cost should be a whole number of rupees.",
        }),
        422,
      );
    view();
    fireEvent.change(await screen.findByLabelText("The idea"), {
      target: { value: "Stargazing" },
    });
    fireEvent.change(screen.getByLabelText("Cost for both of us"), {
      target: { value: "-5" },
    });
    // Sent past the browser's own check, as an old browser would.
    fold(() =>
      fireEvent.submit(screen.getByRole("button", { name: /fold it into the jar/i }).closest("form")!),
    );

    expect((await screen.findByRole("alert")).textContent).toContain(
      "The cost should be a whole number of rupees.",
    );
    const cost = screen.getByLabelText("Cost for both of us");
    expect(cost).toHaveAttribute("aria-invalid", "true");
    expect(screen.getByLabelText("The idea")).not.toHaveAttribute(
      "aria-invalid",
    );
    expect((cost as HTMLInputElement).value).toBe("-5");
    expect(saves()[0]!.body).toMatchObject({ est_cost: "-5" });
  });

  test("a duplicate title can be saved anyway, which says so to the server", async () => {
    let n = 0;
    onSave = () =>
      n++ === 0
        ? json(
            blankForm({ error: "A slip with that name is already in the jar." }),
            422,
          )
        : json({ ok: true, to: "/joy/slips" });
    view();
    fireEvent.change(await screen.findByLabelText("The idea"), {
      target: { value: "Picnic" },
    });
    fireEvent.change(screen.getByLabelText("Cost for both of us"), {
      target: { value: "0" },
    });
    fold(() =>
      fireEvent.click(screen.getByRole("button", { name: /fold it into the jar/i })),
    );
    const anyway = await screen.findByRole("button", { name: /save it anyway/i });
    fold(() => fireEvent.click(anyway));
    expect(await screen.findByText("All the slips")).toBeTruthy();
    expect(saves()).toHaveLength(2);
    expect(saves()[0]!.body).not.toHaveProperty("allow_duplicate");
    expect(saves()[1]!.body).toMatchObject({ allow_duplicate: true });
  });
});
