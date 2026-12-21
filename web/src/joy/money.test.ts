import { expect, test } from "bun:test";
import { datesMoney } from "./money";

// The same cases as `Ctx::money`'s tests in src/joy/ctx.rs: the two must agree.
test("datesMoney writes paise as the Dates API does", () => {
  expect(datesMoney(0)).toBe("Free");
  expect(datesMoney(0, "₹", "₹0")).toBe("₹0");
  expect(datesMoney(120_000)).toBe("₹1,200");
  expect(datesMoney(15_000_000)).toBe("₹1,50,000");
  expect(datesMoney(123_050)).toBe("₹1,230.50");
  expect(datesMoney(7)).toBe("₹0.07");
  expect(datesMoney(-50_000)).toBe("-₹500");
  expect(datesMoney(80_000)).toBe("₹800");
  expect(datesMoney(150_000_000, "$")).toBe("$1,500,000");
});
