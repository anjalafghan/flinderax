import { describe, expect, it, test } from "bun:test";
import { formatPaiseFixed, formatPercent, paiseToInput } from "@/utils/money";

describe("paiseToInput", () => {
  it("writes the rupees the server reads back to the same paise", () => {
    const cases: [number, string][] = [[0, "0"], [7, "0.07"], [50, "0.5"], [100, "1"], [123405, "1234.05"], [123450, "1234.5"], [-5000, "-50"]];
    for (const [p, text] of cases) expect(paiseToInput(p)).toBe(text);
  });
});

describe("formatPercent", () => {
  it("drops needless decimals", () => {
    expect(formatPercent(2500)).toBe("25%");
    expect(formatPercent(2250)).toBe("22.5%");
  });
});

describe("money formatting and parsing, more cases", () => {
  describe("formatters", () => {
    test("formatPaiseFixed always has two decimals, takes paise", () => {
      expect(formatPaiseFixed(123400)).toBe("₹1,234.00");
      expect(formatPaiseFixed(12345650)).toBe("₹1,23,456.50");
    });
  });
});
