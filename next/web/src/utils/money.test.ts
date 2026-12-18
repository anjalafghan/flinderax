import { describe, expect, it, test } from "bun:test";
import { formatCompactINR, formatINR, formatPaiseFixed, formatPercent, formatWholeINR, paiseToInput } from "@/utils/money";

describe("formatINR", () => {
  it("uses Indian grouping and drops zero paise", () => {
    expect(formatINR(0)).toBe("₹0");
    expect(formatINR(6148800)).toBe("₹61,488");
    expect(formatINR(754990000)).toBe("₹75,49,900");
    expect(formatINR(150)).toBe("₹1.50");
    expect(formatINR(-5000)).toBe("-₹50");
  });
});

describe("paiseToInput", () => {
  it("writes the rupees the server reads back to the same paise", () => {
    const cases: [number, string][] = [[0, "0"], [7, "0.07"], [50, "0.5"], [100, "1"], [123405, "1234.05"], [123450, "1234.5"], [-5000, "-50"]];
    for (const [p, text] of cases) expect(paiseToInput(p)).toBe(text);
  });
});

describe("formatCompactINR", () => {
  it("uses k, L and Cr like Indian chart axes", () => {
    expect(formatCompactINR(0)).toBe("₹0");
    expect(formatCompactINR(45_000)).toBe("₹450");
    expect(formatCompactINR(4_520_000)).toBe("₹45.2k");
    expect(formatCompactINR(12_345_600)).toBe("₹1.2L");
    expect(formatCompactINR(150_000_000)).toBe("₹15L");
    expect(formatCompactINR(-5_000_000)).toBe("-₹50k");
    expect(formatCompactINR(30_000_000_000)).toBe("₹30Cr");
  });

  it("takes the sign and whole thousands the charts want", () => {
    const chart = { minus: "\u2212", wholeThousands: true };
    expect(formatCompactINR(4_520_000, chart)).toBe("₹45k");
    expect(formatCompactINR(-4_520_000, chart)).toBe("\u2212₹45k");
    expect(formatCompactINR(12_345_600, chart)).toBe("₹1.2L");
    expect(formatCompactINR(-5_000_000, { minus: "\u2212" })).toBe("\u2212₹50k");
    expect(formatCompactINR(4_520_000, { wholeThousands: true })).toBe("₹45k");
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
    test("formatINR shows paise only when non-zero", () => {
      expect(formatINR(1234500)).toBe("₹12,345");
      expect(formatINR(150)).toBe("₹1.50");
    });
    test("formatWholeINR drops paise with rounding", () => {
      expect(formatWholeINR(150049)).toBe("₹1,500");
      expect(formatWholeINR(150050)).toBe("₹1,501");
      expect(formatWholeINR(0)).toBe("₹0");
    });
    test("formatPaiseFixed always has two decimals, takes paise", () => {
      expect(formatPaiseFixed(123400)).toBe("₹1,234.00");
      expect(formatPaiseFixed(12345650)).toBe("₹1,23,456.50");
    });
  });
});
