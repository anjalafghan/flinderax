import { afterEach, describe, expect, mock, test } from "bun:test";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";

import { CategoryChips, PRESETS } from "./CategoryChips";

afterEach(cleanup);

const names = () => within(screen.getByRole("group", { name: "Categories for Swiggy" })).getAllByRole("button").map((b) => b.textContent);

describe("CategoryChips", () => {
  test("the suggestion comes first, then 8 presets, then More…", () => {
    render(<CategoryChips name="Swiggy" current="transport" suggested="office_travel" onPick={() => {}} />);
    expect(PRESETS.length).toBe(8);
    expect(names()).toEqual(["Office travel?", "Food", "Groceries", "Shopping", "Transport", "Bills", "Health", "Rent", "Other", "More…"]);
    expect(screen.getByRole("button", { name: "Transport" }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("button", { name: "Office travel?" }).getAttribute("aria-pressed")).toBe("false");
  });

  test("with no suggestion, what the row is filed under comes first; nothing when uncategorised", () => {
    const { rerender } = render(<CategoryChips name="Swiggy" current="fuel" suggested={null} onPick={() => {}} />);
    expect(names()[0]).toBe("Fuel");
    expect(screen.getByRole("button", { name: "Fuel" }).getAttribute("aria-pressed")).toBe("true");
    rerender(<CategoryChips name="Swiggy" current="uncategorized" suggested={null} onPick={() => {}} />);
    expect(names().length).toBe(9);
    expect(names()[0]).toBe("Food");
  });

  test("a tap files that category; More… opens the full list", () => {
    const pick = mock<(category: string) => void>(() => {});
    render(<CategoryChips name="Swiggy" current="uncategorized" suggested="food" onPick={pick} />);
    fireEvent.click(screen.getByRole("button", { name: "Groceries" }));
    expect(pick).toHaveBeenLastCalledWith("groceries");
    expect(screen.queryByRole("combobox")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "More…" }));
    const all = screen.getByRole("combobox", { name: "Category for Swiggy" }) as HTMLSelectElement;
    expect(all.options.length).toBeGreaterThan(25);
    fireEvent.change(all, { target: { value: "fuel" } });
    expect(pick).toHaveBeenLastCalledWith("fuel");
  });

  test("every chip is at least 44 px tall", () => {
    render(<CategoryChips name="Swiggy" current="food" suggested={null} onPick={() => {}} />);
    for (const b of within(screen.getByRole("group", { name: "Categories for Swiggy" })).getAllByRole("button")) expect(b.className).toContain("min-h-11");
  });
});
