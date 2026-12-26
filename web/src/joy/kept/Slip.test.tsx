import { afterEach, beforeEach, describe, expect, spyOn, test } from "bun:test";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import { renderPage } from "@/test/page";

import { KeptContext, type KeptCtx } from "./ctx";
import { SealedSlip, Slip } from "./Slip";
import type { KeptView } from "./types";

// Synthetic data only: a date between A and B.
const kept = (over: Partial<KeptView> = {}): KeptView => ({
  id: 12,
  sealed: false,
  title: "Rooftop dinner",
  setting: "local",
  place: "Bandra",
  day: "2026-11-14",
  day_label: "14 Nov",
  rating: null,
  note: "",
  from_name: "",
  surprise_for: "",
  can_reveal: false,
  hints: [],
  planned_label: "",
  planned_input: "",
  ics_url: "",
  photo_url: null,
  photos: [],
  can_add_photo: true,
  linked_txns: [],
  cost_est: "₹2,000",
  cost_actual: "",
  cost_actual_raw: "",
  cost_diff: "",
  cost_over: false,
  cabs: [],
  pair_ids: "",
  lines: {
    can_write: false,
    mine: "",
    theirs: "",
    theirs_waiting: false,
    partner: "B",
  },
  ...over,
});

let calls: { url: string; body: unknown }[];
let finished: { to: string }[];
let revealedId: number | null;
const realFetch = globalThis.fetch;

beforeEach(() => {
  calls = [];
  finished = [];
  revealedId = null;
  globalThis.fetch = (async (url: string, init?: RequestInit) => {
    calls.push({
      url: String(url),
      body: init?.body ? JSON.parse(String(init.body)) : undefined,
    });
    if (String(url).endsWith("/candidates")) return Response.json({ candidates: [] });
    return new Response(JSON.stringify({ ok: true, to: "/joy/kept" }), {
      status: 200,
    });
  }) as unknown as typeof fetch;
});
afterEach(() => {
  globalThis.fetch = realFetch;
});

function view(ui: React.ReactNode) {
  const ctx: KeptCtx = {
    currency: "₹",
    finish: async (go) => {
      finished.push(go);
    },
    refresh: async () => {},
    revealed: null,
    setRevealed: (id) => {
      revealedId = id;
    },
  };
  return renderPage(
    <KeptContext.Provider value={ctx}>
      <ol>{ui}</ol>
    </KeptContext.Provider>,
  );
}

const posted = (path: string) =>
  calls.filter((c) => c.url === `/api/dates${path}`);

describe("a surprise on Kept", () => {
  test("the planner of a sealed surprise can reveal it, which opens it on the server", async () => {
    view(
      <Slip
        h={kept({ surprise_for: "B", can_reveal: true })}
        index={0}
      />,
    );
    // The planner sees the title, and that it is still sealed for the other one.
    expect(screen.getByRole("heading", { name: "Rooftop dinner" })).toBeTruthy();
    expect(screen.getByText(/surprise for B · sealed/)).toBeTruthy();
    expect(screen.getByText("Reveal it")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Yes, open it" }));
    await waitFor(() => expect(posted("/history/12/reveal")).toHaveLength(1));
    await waitFor(() => expect(finished).toHaveLength(1));
    expect(revealedId).toBe(12);
  });

  test("a date that is not your surprise to open offers no reveal", () => {
    view(<Slip h={kept()} index={0} />);
    expect(screen.queryByText("Reveal it")).toBeNull();
    expect(screen.queryByRole("button", { name: "Yes, open it" })).toBeNull();
  });

  test("a surprise sealed for you shows who it is from and the hints, never the title or place", () => {
    view(
      <SealedSlip
        h={kept({
          sealed: true,
          // What the server sends a partner has no title; even if it did, it must not show.
          title: "Rooftop dinner",
          from_name: "A",
          hints: ["Dress warm", "Evening"],
        })}
        index={0}
      />,
    );
    expect(
      screen.getByRole("heading", { name: "A surprise from A" }),
    ).toBeTruthy();
    expect(screen.getByText("Dress warm")).toBeTruthy();
    expect(screen.getByText("Evening")).toBeTruthy();
    expect(screen.queryByText(/Rooftop dinner/)).toBeNull();
    expect(screen.queryByText(/Bandra/)).toBeNull();
    // Nothing to act on but the calendar: no reveal, rating or removal.
    expect(screen.queryByText("Reveal it")).toBeNull();
    expect(screen.queryByText("Remove from Kept")).toBeNull();
  });
});

describe("what a kept date offers", () => {
  test("opens the fields and photo controls together, with date removal last", () => {
    const { container } = view(<Slip h={kept({
      photos: [{ id: 1, url: "/p/1" }, { id: 2, url: "/p/2" }],
      cabs: [{ name: "A", fare: "100" }],
    })} index={0} />);
    expect(container.querySelector("details")).toBeNull();
    expect(screen.getByLabelText("The day it happened")).toBeTruthy();
    expect(screen.getByLabelText("When is it?")).toBeTruthy();
    expect(screen.getByLabelText("A’s cab fare, one way")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Make photo 2 of 2 the main photo" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Remove photo 1 of 2" })).toBeTruthy();
    expect(screen.getAllByRole("button").at(-1)).toHaveTextContent("Remove from Kept");
  });

  test("saving what it cost posts the amount to that date, and whether to fix the estimate", async () => {
    view(<Slip h={kept()} index={0} />);
    expect(screen.queryByText("More")).toBeNull();
    fireEvent.change(
      screen.getByLabelText(/what did the plan itself cost/i),
      { target: { value: " 2400 " } },
    );
    // On by default; turned off here, so the jar's estimate is left alone.
    const also = screen.getByLabelText(/also update this slip’s estimate/i);
    expect(also).toBeChecked();
    fireEvent.click(also);
    fireEvent.submit(
      screen.getByLabelText(/what did the plan itself cost/i).closest("form")!,
    );
    await waitFor(() => expect(posted("/history/12/cost")).toHaveLength(1));
    expect(posted("/history/12/cost")[0]!.body).toEqual({
      actual: "2400",
      update_estimate: "",
    });
  });

  test("removing it from Kept asks first, and only then posts the delete", async () => {
    const confirm = spyOn(window, "confirm").mockImplementation(() => false);
    view(<Slip h={kept()} index={0} />);
    const yes = screen.getByRole("button", { name: /Remove from Kept/ });

    fireEvent.click(yes);
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(posted("/history/12/delete")).toHaveLength(0);

    confirm.mockImplementation(() => true);
    fireEvent.click(yes);
    await waitFor(() => expect(posted("/history/12/delete")).toHaveLength(1));
    await waitFor(() => expect(finished).toHaveLength(1));
    confirm.mockRestore();
  });
});

describe("a recent or planned date", () => {
  test("our lines and Add photos show without Change this date", () => {
    view(<Slip h={kept()} compact index={0} />);
    expect(screen.getByRole("heading", { name: "our lines" })).toBeTruthy();
    expect(screen.getByText("Add photos")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Change this date" })).toBeTruthy();
  });
});

describe("changing the time of a kept date", () => {
  test("an expected cost goes with the time", async () => {
    view(<Slip h={kept({ planned_label: "Sat 9 Nov", planned_input: "2026-11-09T19:00", pair_ids: "12" })} compact index={0} />);
    expect(screen.queryByLabelText("When is it?")).toBeNull();
    expect(calls).toHaveLength(0);
    fireEvent.click(screen.getByRole("button", { name: "Change this date" }));
    expect(screen.getByLabelText("The day it happened")).toBeTruthy();
    fireEvent.change(screen.getByLabelText(/what do you expect it to cost/i), {
      target: { value: " 7000 " },
    });
    fireEvent.submit(screen.getByLabelText("When is it?").closest("form")!);
    await waitFor(() => expect(posted("/history/when")).toHaveLength(1));
    expect(posted("/history/when")[0]!.body).toEqual({
      ids: "12",
      at: "2026-11-09T19:00",
      cost: "7000",
    });
  });

  test("a planned date can stop sharing its link; one with no time has nothing to stop", async () => {
    const { unmount } = view(
      <Slip h={kept({ planned_label: "Sat 9 Nov", planned_input: "2026-11-09T19:00" })} index={0} />,
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Stop sharing the envelope link" }),
    );
    await waitFor(() => expect(posted("/history/12/unshare")).toHaveLength(1));
    unmount();
    view(<Slip h={kept()} index={0} />);
    expect(screen.queryByRole("button", { name: /stop sharing/i })).toBeNull();
  });
});
