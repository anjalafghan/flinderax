import { describe, expect, test } from "bun:test";
import { JAR_TABS, ME_TABS, MONEY_TABS, PLACES, US_TABS, jarTabFor, placeFor, placeLabel, subTabFor, subTabsFor } from "./places";

describe("places", () => {
  test("four places, in order", () => {
    expect(PLACES.map((p) => [p.label, p.to])).toEqual([
      ["Today", "/"],
      ["Money", "/money"],
      ["Us", "/joy"],
      ["Me", "/me"],
    ]);
    expect(JAR_TABS.map((t) => t.label)).toEqual(["Jar", "Slips", "Kept", "Museum", "Calendar", "Year", "Regulars", "Middle"]);
  });
  test("each place has its own tab colour", () => {
    expect(PLACES.map((p) => [p.label, p.tint])).toEqual([
      ["Today", "text-accent-amber"],
      ["Money", "text-accent-emerald"],
      ["Us", "text-accent-red"],
      ["Me", "text-accent-blue"],
    ]);
  });
  test("a path lights up its place; Today only on /", () => {
    expect(placeFor("/")?.label).toBe("Today");
    expect(placeFor("/joy/slips/4")?.label).toBe("Us");
    expect(placeFor("/money")?.label).toBe("Money");
    expect(placeFor("/me")?.label).toBe("Me");
    expect(placeFor("/people")?.label).toBe("Us");
    expect(placeFor("/people/p1")?.label).toBe("Us");
    expect(placeFor("/peopleish")).toBeUndefined();
    expect(placeLabel("/people")).toBe("Us · People");
    expect(placeFor("/nowhere")).toBeUndefined();
    expect(placeFor("/joyful")).toBeUndefined();
  });
  test("the Jar tab is lit only on the jar itself", () => {
    expect(jarTabFor("/joy")?.label).toBe("Jar");
    expect(jarTabFor("/joy/")?.label).toBe("Jar");
    expect(jarTabFor("/joy/slips/new")?.label).toBe("Slips");
    expect(jarTabFor("/joy/year/2026/3")?.label).toBe("Year");
    expect(placeLabel("/joy/kept")).toBe("Us · Kept");
    expect(placeLabel("/me")).toBe("Me · Habits");
  });
  test("each place has its tabs, in the owner's order", () => {
    expect(MONEY_TABS.map((t) => [t.label, t.to])).toEqual([
      ["Overview", "/money"],
      ["Spending", "/money/transactions"],
      ["Cards", "/money/cards"],
      ["Accounts", "/money/accounts"],
      ["Budget", "/money/budget"],
    ]);
    expect(US_TABS.map((t) => t.label)).toEqual([...JAR_TABS.map((t) => t.label), "People"]);
    expect(ME_TABS.map((t) => [t.label, t.to])).toEqual([
      ["Habits", "/me"],
      ["This week", "/me/week"],
      ["Month review", "/me/review"],
      ["Treats", "/me/treats"],
      ["Health", "/me/health"],
      ["Settings", "/me/settings"],
    ]);
    expect(subTabsFor("/")).toEqual([]);
    expect(subTabsFor("/nowhere")).toEqual([]);
  });
  test("a path lights the tab of its page", () => {
    expect(subTabsFor("/money/goals")).toBe(MONEY_TABS);
    expect(subTabFor("/money/goals")?.label).toBe("Budget");
    expect(subTabFor("/money/fixed")?.label).toBe("Budget");
    expect(subTabFor("/money/plan")?.label).toBe("Budget");
    expect(subTabFor("/money")?.label).toBe("Overview");
    expect(subTabFor("/money/cards/c1")?.label).toBe("Cards");
    expect(subTabFor("/money/transactions")?.label).toBe("Spending");
    expect(subTabFor("/money/transactions/payees")?.label).toBe("Spending");
    expect(subTabsFor("/people")).toBe(US_TABS);
    expect(subTabFor("/people")?.label).toBe("People");
    expect(subTabFor("/people/p1")?.label).toBe("People");
    expect(subTabFor("/joy/slips")?.label).toBe("Slips");
    expect(subTabsFor("/me/review")).toBe(ME_TABS);
    expect(subTabFor("/me/review")?.label).toBe("Month review");
    expect(subTabFor("/me")?.label).toBe("Habits");
    expect(subTabFor("/me/health")?.label).toBe("Health");
    expect(placeLabel("/money/goals")).toBe("Money · Budget");
  });
});
