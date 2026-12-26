import { describe, expect, test } from "bun:test";
import {
  applyRelax,
  budgetLabel,
  compact,
  EMPTY_FILTERS,
  filtersToForm,
  PUT_BACK_REASONS,
  putBackForm,
  stampDate,
  toggleSetting,
  toggleStart,
} from "./form";

describe("form serialisation", () => {
  test("an empty sentence only says when", () => {
    expect(filtersToForm({ ...EMPTY_FILTERS, when: "2026-11-05" })).toEqual({
      when: "2026-11-05",
    });
    expect(filtersToForm(EMPTY_FILTERS)).toEqual({});
    expect(filtersToForm({ ...EMPTY_FILTERS, fresh: "1" })).toEqual({
      fresh: "1",
    });
    // From the middle, the server works the filters out itself; "something new" is not sent.
    expect(filtersToForm({ ...EMPTY_FILTERS, fresh: "1" }, true)).toEqual({
      middle: "1",
    });
  });
  test("filled blanks go over as strings, places as a list", () => {
    const f = {
      ...EMPTY_FILTERS,
      when: "any",
      start: "office" as const,
      budget: " 2000 ",
      max_duration: "half_day",
      settings: ["home", "local"],
      tag: "cozy",
      energy: "low",
      max_km: "30",
      from: "1",
    };
    expect(filtersToForm(f)).toEqual({
      when: "any",
      start: "office",
      budget: "2000",
      max_duration: "half_day",
      settings: ["home", "local"],
      tag: "cozy",
      energy: "low",
      max_km: "30",
      from: "1",
    });
  });
  test("drawing from the middle sends only that, and when/start", () => {
    const f = {
      ...EMPTY_FILTERS,
      when: "2026-11-05",
      budget: "500",
      tag: "cozy",
      start: "home" as const,
    };
    expect(filtersToForm(f, true)).toEqual({
      middle: "1",
      when: "2026-11-05",
      start: "home",
    });
  });
  test("compact drops empties and blank list items", () => {
    expect(compact({ budget: "", tag: "x", settings: ["", ""] })).toEqual({
      tag: "x",
    });
  });
  test("tapping a place circles it; tapping again un-circles it", () => {
    expect(toggleSetting(["home"], "local")).toEqual(["home", "local"]);
    expect(toggleSetting(["home", "local"], "home")).toEqual(["local"]);
    expect(toggleStart("", "office")).toBe("office");
    expect(toggleStart("office", "office")).toBe("");
    expect(toggleStart("office", "home")).toBe("home");
  });
});

describe("put back and relax", () => {
  // The server's `state` is the kept filters plus where the draw has got to, WITHOUT reroll.
  const state = {
    when: "2026-11-05",
    budget: "1500",
    settings: ["home"],
    excluded: "4,9",
    current: "9",
  };
  test("put back is the server's state plus reroll=1", () => {
    expect(putBackForm(state)).toEqual({ ...state, reroll: "1" });
  });
  test("put back can say why, and only with a reason the server knows", () => {
    expect(putBackForm(state, "too_far")).toEqual({
      ...state,
      reroll: "1",
      reason: "too_far",
    });
    expect(putBackForm(state, "nonsense" as never).reason).toBeUndefined();
    expect(PUT_BACK_REASONS.map((r) => r.value)).toEqual([
      "not_tonight",
      "too_far",
      "too_pricey",
      "not_my_thing",
    ]);
  });
  test("put back does not mutate the card's state", () => {
    const copy = structuredClone(state);
    putBackForm(state);
    expect(state).toEqual(copy);
  });
  test("relaxing writes the loosened filters back into the sentence", () => {
    const f = {
      ...EMPTY_FILTERS,
      when: "2026-11-05",
      budget: "500",
      settings: ["home"],
      tag: "cozy",
    };
    const next = applyRelax(f, {
      when: "any",
      budget: "800",
      settings: ["home", "local"],
    });
    expect(next.budget).toBe("800");
    expect(next.when).toBe("any");
    expect(next.settings).toEqual(["home", "local"]);
    expect(next.tag).toBe(""); // the relax form didn't keep it
    expect(f.budget).toBe("500");
  });
});

describe("stamp date", () => {
  test("the server's date wins; otherwise today, as Joy stamps it", () => {
    expect(stampDate("14 · 10 · 2026")).toBe("14 · 10 · 2026");
    expect(stampDate("", new Date(2026, 10, 8))).toBe("08 · 11 · 2026");
  });
});

describe("budgetLabel", () => {
  // Says what the draw will read: an amount the server takes, else any budget (review m4).
  test("an amount is shown as typed", () => {
    expect(budgetLabel("1,500")).toBe("₹1,500");
    expect(budgetLabel(" ₹ 2000.5 ")).toBe("₹2000.5");
  });
  test("blank, nought or not an amount is any budget", () => {
    for (const t of ["", "  ", "0", "0.00", "abc", "12.345", "-500", "1.2.3", "₹"]) expect(budgetLabel(t)).toBe("Any budget");
  });
});
