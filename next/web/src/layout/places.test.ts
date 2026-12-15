import { describe, expect, test } from "bun:test";
import { JAR_TABS, PLACES, jarTabFor, placeFor, placeLabel } from "./places";

describe("places", () => {
  test("four places, in order", () => {
    expect(PLACES.map((p) => [p.label, p.to])).toEqual([
      ["Today", "/"],
      ["Money", "/money"],
      ["Us", "/joy"],
      ["Me", "/me"],
    ]);
    expect(JAR_TABS.map((t) => t.label)).toEqual(["Jar", "Slips", "Kept", "Museum", "Calendar", "Regulars", "Middle"]);
  });
  test("a path lights up its place; Today only on /", () => {
    expect(placeFor("/")?.label).toBe("Today");
    expect(placeFor("/joy/slips/4")?.label).toBe("Us");
    expect(placeFor("/money")?.label).toBe("Money");
    expect(placeFor("/me")?.label).toBe("Me");
    expect(placeFor("/people")?.label).toBe("Us");
    expect(placeFor("/people/p1")?.label).toBe("Us");
    expect(placeFor("/peopleish")).toBeUndefined();
    expect(placeLabel("/people")).toBe("Us");
    expect(placeFor("/nowhere")).toBeUndefined();
    expect(placeFor("/joyful")).toBeUndefined();
  });
  test("the Jar tab is lit only on the jar itself", () => {
    expect(jarTabFor("/joy")?.label).toBe("Jar");
    expect(jarTabFor("/joy/")?.label).toBe("Jar");
    expect(jarTabFor("/joy/slips/new")?.label).toBe("Slips");
    expect(jarTabFor("/joy/year/2026/3")?.label).toBe("Calendar");
    expect(placeLabel("/joy/kept")).toBe("Us · Kept");
    expect(placeLabel("/me")).toBe("Me");
  });
});
