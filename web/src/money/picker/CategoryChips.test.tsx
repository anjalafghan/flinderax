import { afterEach, describe, expect, mock, test } from "bun:test";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";

import { CategoryChips, PRESETS } from "./CategoryChips";

afterEach(cleanup);

const names = (payee = "Swiggy") => within(screen.getByRole("group", { name: `Categories for ${payee}` })).getAllByRole("button").map((b) => b.textContent);

describe("CategoryChips", () => {
  test("the suggestion comes first, then 8 presets, then More…", () => {
    render(<CategoryChips name="Swiggy" current="shopping" suggested="food" onPick={() => {}} />);
    expect(PRESETS.length).toBe(8);
    expect(names()).toEqual(["Eating out?", "Groceries", "Shopping", "My travel", "Bills", "Health", "Rent", "Other", "More…"]);
    expect(screen.getByRole("button", { name: "Shopping" }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("button", { name: "Eating out?" }).getAttribute("aria-pressed")).toBe("false");
  });

  test("for a ride (a cab, a rickshaw, a bus or a train), Office travel, My travel and Date travel come first", () => {
    // A cab the rules filed as my travel.
    const { rerender } = render(<CategoryChips name="Uber" current="travel" suggested={null} onPick={() => {}} />);
    expect(names("Uber").slice(0, 4)).toEqual(["Office travel", "My travel", "Date travel", "Eating out"]);
    expect(screen.getByRole("button", { name: "My travel" }).getAttribute("aria-pressed")).toBe("true");
    // A train the server suggests as the commute.
    rerender(<CategoryChips name="Uber" current="uncategorized" suggested="office_travel" onPick={() => {}} />);
    expect(names("Uber").slice(0, 3)).toEqual(["Office travel?", "My travel", "Date travel"]);
    expect(names("Uber").filter((n) => n === "My travel").length).toBe(1);
  });

  test("with no suggestion, what the row is filed under comes first; nothing when uncategorised", () => {
    const { rerender } = render(<CategoryChips name="Swiggy" current="household" suggested={null} onPick={() => {}} />);
    expect(names()[0]).toBe("Household");
    expect(screen.getByRole("button", { name: "Household" }).getAttribute("aria-pressed")).toBe("true");
    rerender(<CategoryChips name="Swiggy" current="uncategorized" suggested={null} onPick={() => {}} />);
    expect(names().length).toBe(9);
    expect(names()[0]).toBe("Eating out");
  });

  test("a tap files that category; More… opens the full list, tags under their group", () => {
    const pick = mock<(category: string) => void>(() => {});
    render(<CategoryChips name="Swiggy" current="uncategorized" suggested="food" onPick={pick} />);
    fireEvent.click(screen.getByRole("button", { name: "Groceries" }));
    expect(pick).toHaveBeenLastCalledWith("groceries");
    expect(screen.queryByRole("combobox")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "More…" }));
    const all = screen.getByRole("combobox", { name: "Category for Swiggy" }) as HTMLSelectElement;
    const groups = [...all.querySelectorAll("optgroup")].map((g) => g.label);
    expect(groups).toEqual(["Food", "Travel", "Dates", "Home & bills", "Me", "People & giving", "Other", "Not spending"]);
    const travel = [...all.querySelectorAll("optgroup")][1]!;
    expect([...travel.querySelectorAll("option")].map((o) => o.textContent)).toEqual(["Office travel", "My travel"]);
    // The merged tags are gone.
    expect([...all.options].map((o) => o.value)).not.toContain("transport");
    fireEvent.change(all, { target: { value: "date_travel" } });
    expect(pick).toHaveBeenLastCalledWith("date_travel");
  });

  test("every chip is at least 44 px tall", () => {
    render(<CategoryChips name="Swiggy" current="food" suggested={null} onPick={() => {}} />);
    for (const b of within(screen.getByRole("group", { name: "Categories for Swiggy" })).getAllByRole("button")) expect(b.className).toContain("min-h-11");
  });
});
