import { describe, expect, test } from "bun:test";
import { fireEvent, screen, waitFor } from "@testing-library/react";
import { mockApi, renderPage } from "@/test/page";

import type { ActivityView, Group } from "../api";
import SlipsPage from "./SlipsPage";

// Synthetic data only.
const slip = (id: number, over: Partial<ActivityView> = {}): ActivityView =>
  ({
    id, title: `Idea number ${id}`, notes: "", place: "", cost: "Free", duration: "Evening",
    setting: "At home", setting_key: "home", tags: [], distances: [], km: null, maps_url: null,
    times_done: 0, generated: false, pairs: [], closed_label: "", door: "", url: "", checked: "",
    ...over,
  }) as ActivityView;

const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => slip(from + i));
const groups: Group[] = [
  { key: "home", label: "At home", items: range(1, 40) },
  { key: "travel", label: "Travel", items: [...range(41, 59), slip(60, { title: "Lantern boat", cost: "₹900" })] },
];

async function open(path = "/joy/slips") {
  mockApi({ "/api/dates/slips": { me_name: "Asha", groups, archived: [], total: 60 } });
  const r = renderPage(<SlipsPage />, { path });
  await screen.findByRole("heading", { level: 1, name: "Slips" });
  return r;
}
const drawn = () => document.querySelectorAll(".slip").length;

describe("slips in batches", () => {
  test("draws a batch, keeps the full counts, and the button brings more", async () => {
    await open();
    expect(drawn()).toBe(24);
    expect(screen.getByText("60 slips in the jar")).toBeTruthy();
    expect(screen.getByText("40 slips")).toBeTruthy();
    expect(screen.getByRole("link", { name: /Travel 20/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Show more" }));
    expect(drawn()).toBe(48);
    fireEvent.click(screen.getByRole("button", { name: "Show more" }));
    expect(drawn()).toBe(60);
    expect(screen.queryByRole("button", { name: "Show more" })).toBeNull();
  });

  test("search looks through the slips not yet drawn", async () => {
    await open();
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "lantern" } });
    expect(screen.getByRole("link", { name: "Lantern boat" })).toBeTruthy();
    expect(screen.getByText("1 slip matches")).toBeTruthy();
  });

  test("an address naming a late slip draws as far as it", async () => {
    await open("/joy/slips#slip-60");
    await waitFor(() => expect(document.getElementById("slip-60")).toBeTruthy());
  });

  test("a jump chip reaches a group not yet drawn", async () => {
    await open();
    expect(document.getElementById("g-travel")).toBeNull();
    fireEvent.click(screen.getByRole("link", { name: /Travel/ }));
    await waitFor(() => expect(document.getElementById("g-travel")).toBeTruthy());
  });
});

describe("the filter button", () => {
  test("says how many are set, and Clear resets them", async () => {
    await open();
    const filter = screen.getByRole("button", { name: "Filter" });
    expect(filter.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("button", { name: "Clear" })).toBeNull();
    fireEvent.click(filter);
    expect(filter.getAttribute("aria-expanded")).toBe("true");
    fireEvent.change(screen.getByRole("combobox", { name: "Cost" }), { target: { value: "0" } });
    fireEvent.change(screen.getByRole("combobox", { name: "Order" }), { target: { value: "cheapest" } });
    expect(screen.getByRole("button", { name: "Filter (2)" })).toBeTruthy();
    expect(screen.getByText("59 slips match")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    expect(screen.getByRole("button", { name: "Filter" })).toBeTruthy();
    expect(drawn()).toBe(24);
  });
});
