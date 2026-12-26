import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";

import type { HealthOut } from "@/services/generated";
import { renderPage } from "@/test/page";
import Health from "./Health";

const realFetch = globalThis.fetch;

const out: HealthOut = {
  weight: [
    { mark_id: "m1", on: "2025-09-13", value_x10: 720 },
    { mark_id: "m2", on: "2026-03-13", value_x10: 712 },
    { mark_id: "m3", on: "2026-09-13", value_x10: 705 },
  ],
  waist: [{ mark_id: "m4", on: "2026-09-13", value_x10: 820 }],
  last_checkup: null,
  due: "Time for this quarter's weight and waist",
  next_due: "2026-12-13",
};

let posts: { url: string; body: Record<string, unknown>; key: string | null }[] = [];

function serve() {
  posts = [];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = new URL(String(input), "http://x").pathname;
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response(JSON.stringify(out), { status: 200 });
    }
    return url === "/api/health" ? new Response(JSON.stringify(out), { status: 200 }) : new Response("{}", { status: 404 });
  }) as unknown as typeof fetch;
}

afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

describe("Health", () => {
  test("the chart has one point per reading, oldest first", async () => {
    serve();
    const { container } = renderPage(<Health />);
    expect(await screen.findByText("Time for this quarter's weight and waist")).toBeTruthy();
    const dots = [...container.querySelectorAll("circle[data-measure='weight']")];
    expect(dots.map((d) => d.getAttribute("data-value"))).toEqual(["720", "712", "705"]);
    expect(dots.map((d) => d.getAttribute("data-on"))).toEqual(["2025-09-13", "2026-03-13", "2026-09-13"]);
    // One reading is a figure, not a trend.
    expect(container.querySelectorAll("circle[data-measure='waist']").length).toBe(0);
    expect(screen.getByText(/The chart starts with your third reading/)).toBeTruthy();
    // Years on the x axis.
    expect(screen.getAllByText("2026").length).toBeGreaterThan(0);
  });

  test("Add posts the typed value as text", async () => {
    serve();
    renderPage(<Health />);
    fireEvent.click(await screen.findByRole("button", { name: "Add weight" }));
    fireEvent.change(await screen.findByLabelText("Weight (kg)"), { target: { value: "70.5" } });
    fireEvent.click(screen.getByRole("button", { name: "Add weight" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/health/add");
    expect(posts[0]!.body.kind).toBe("weight");
    expect(posts[0]!.body.value).toBe("70.5");
    expect(typeof posts[0]!.body.measured_on).toBe("string");
    expect(posts[0]!.key).toBeTruthy();
  });

  test("a note is sent only when typed", async () => {
    serve();
    renderPage(<Health />);
    const list = await screen.findByRole("list", { name: "Recent weight readings" });
    expect(list).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Add weight" }));
    fireEvent.change(await screen.findByLabelText("Weight (kg)"), { target: { value: "70.1" } });
    fireEvent.change(screen.getAllByLabelText("Note (optional)")[0]!, { target: { value: "after the trip" } });
    fireEvent.click(screen.getByRole("button", { name: "Add weight" }));
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.body.note).toBe("after the trip");
  });

  test("recent readings list newest first, each with Delete (asked once) sending its mark_id", async () => {
    serve();
    renderPage(<Health />);
    const list = await screen.findByRole("list", { name: "Recent weight readings" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows.map((r) => r.textContent)).toEqual(["13 Sep 2026 · 70.5 kg", "13 Mar 2026 · 71.2 kg", "13 Sep 2025 · 72.0 kg"]);
    fireEvent.click(within(rows[1]!).getByRole("button", { name: /71.2 kg/ }));
    const sheet = screen.getByRole("dialog", { name: "Weight on 13 Mar 2026" });
    const del = within(sheet).getByRole("button", { name: "Delete" });
    fireEvent.click(del);
    // The first tap only asks.
    expect(posts.length).toBe(0);
    fireEvent.click(del);
    await waitFor(() => expect(posts.length).toBe(1));
    expect(posts[0]!.url).toBe("/api/health/delete");
    expect(posts[0]!.body).toEqual({ mark_id: "m2" });
  });

  test("says when the next weigh-in is due", async () => {
    serve();
    renderPage(<Health />);
    expect(await screen.findByText("Next weigh-in by 13 Dec 2026")).toBeTruthy();
  });
});
