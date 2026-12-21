import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";

import { pillClass } from "@/components/ui/panel";
import { cn } from "./cn";

/** The type scale's names (`--text-label-sm: 12px;` → `label-sm`), read from index.css. */
const scale = [...readFileSync(new URL("../index.css", import.meta.url), "utf8").matchAll(/--text-([a-z0-9-]+?):/g)]
  .map((m) => m[1]!)
  .filter((n) => !/--/.test(n));

describe("cn", () => {
  test("keeps the pill's label size beside its ink colour (the Sign out pill is 12px/600)", () => {
    const classes = cn(pillClass, "mt-6 min-h-10 px-5").split(" ");
    expect(classes).toContain("text-label-sm");
    expect(classes).toContain("text-foreground");
    expect(classes).toContain("min-h-10");
    expect(classes).not.toContain("min-h-8");
  });

  test("every size in the type scale is a size, not a colour", () => {
    expect(scale).toContain("label-sm");
    for (const size of new Set(scale)) {
      expect(cn(`text-${size}`, "text-foreground")).toBe(`text-${size} text-foreground`);
      // A later size replaces an earlier one.
      expect(cn("text-body-md", `text-${size}`)).toBe(`text-${size}`);
    }
  });
});
