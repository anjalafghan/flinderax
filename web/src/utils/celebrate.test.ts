import { describe, expect, test } from "bun:test";

import { keptMilestone } from "./celebrate";

describe("keptMilestone", () => {
  test("names the biggest kept-dates count reached, and nothing before the first", () => {
    expect(keptMilestone(0)).toBeNull();
    expect(keptMilestone(1)).toBe("kept:1");
    expect(keptMilestone(4)).toBe("kept:1");
    expect(keptMilestone(12)).toBe("kept:10");
    expect(keptMilestone(140)).toBe("kept:100");
  });
});
