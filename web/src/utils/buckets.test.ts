import { describe, expect, it, test } from "bun:test";
import { defaultBucket } from "@/utils/buckets";

describe("defaultBucket", () => {
  it("matches the backend defaults", () => {
    expect(defaultBucket("sip")).toBe("savings");
    expect(defaultBucket("rd")).toBe("savings");
    expect(defaultBucket("subscription")).toBe("wants");
    expect(defaultBucket("donation")).toBe("wants");
    expect(defaultBucket("bills")).toBe("needs");
    expect(defaultBucket("gym")).toBe("needs");
    expect(defaultBucket("other")).toBe("needs");
  });
});

describe("bucket defaults, category by category", () => {
  // Must agree with `default_bucket` in src/planner/mod.rs (see categories_map_to_default_buckets).
  describe("defaultBucket", () => {
    test("savings categories", () => {
      for (const c of ["sip", "rd", "savings", "investment"])
        expect(defaultBucket(c)).toBe("savings");
    });
    test("spending categories", () => {
      for (const c of [
        "subscription",
        "donation",
        "entertainment",
        "shopping",
        "dates",
        "gifts",
        "travel",
      ])
        expect(defaultBucket(c)).toBe("wants");
    });
    test("everything else is a need", () => {
      for (const c of [
        "bills",
        "emi",
        "house",
        "rent",
        "family",
        "phone",
        "internet",
        "transport",
        "car",
        "insurance",
        "health",
        "gym",
        "fees",
        "other",
      ])
        expect(defaultBucket(c)).toBe("needs");
    });
  });
});
