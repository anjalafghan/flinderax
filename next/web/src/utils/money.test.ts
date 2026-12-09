import { describe, expect, it, test } from "bun:test";
import { formatCompactINR, formatINR, formatPaiseFixed, formatPercent, formatWholeINR, paiseToInput, parseAmountOrPercent, toPaise } from "@/utils/money";

describe("toPaise", () => {
  it("parses whole and decimal rupees without float error", () => {
    expect(toPaise("1234")).toBe(123400);
    expect(toPaise("1234.5")).toBe(123450);
    expect(toPaise("1234.05")).toBe(123405);
    expect(toPaise("0.07")).toBe(7);
    expect(toPaise("19.99")).toBe(1999);
    expect(toPaise(".5")).toBe(50);
  });

  it("ignores ₹, commas and spaces", () => {
    expect(toPaise("₹ 61,488")).toBe(6148800);
    expect(toPaise("1,23,456.78")).toBe(12345678);
  });

  it("allows negatives (balances can be overdrawn)", () => {
    expect(toPaise("-50")).toBe(-5000);
  });

  it("rejects anything that is not a plain amount", () => {
    for (const bad of ["", " ", "abc", "12.345", "1.2.3", "--5", "-", "."]) {
      expect(toPaise(bad)).toBeNull();
    }
  });
});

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
  it("round-trips through toPaise", () => {
    for (const p of [0, 7, 50, 100, 123405, 123450, -5000]) {
      expect(toPaise(paiseToInput(p))).toBe(p);
    }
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

describe("parseAmountOrPercent", () => {
  it("reads percentages as basis points", () => {
    expect(parseAmountOrPercent("25%")).toEqual({ kind: "percent", bps: 2500 });
    expect(parseAmountOrPercent(" 22.5 % ")).toEqual({
      kind: "percent",
      bps: 2250,
    });
    expect(parseAmountOrPercent("33.33%")).toEqual({
      kind: "percent",
      bps: 3333,
    });
    expect(parseAmountOrPercent("0%")).toEqual({ kind: "percent", bps: 0 });
    expect(parseAmountOrPercent("100%")).toEqual({
      kind: "percent",
      bps: 10000,
    });
  });

  it("reads plain numbers as rupee amounts", () => {
    expect(parseAmountOrPercent("18875")).toEqual({
      kind: "amount",
      paise: 1_887_500,
    });
    expect(parseAmountOrPercent("₹18,875.50")).toEqual({
      kind: "amount",
      paise: 1_887_550,
    });
  });

  it("treats blank as empty and junk as invalid", () => {
    expect(parseAmountOrPercent("  ")).toEqual({ kind: "empty" });
    for (const bad of ["abc", "%", "25 %%", "101%", "-5%", "12.345%", "-100"]) {
      expect(parseAmountOrPercent(bad)).toEqual({ kind: "invalid" });
    }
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

  describe("toPaise", () => {
    test("parses plain amounts without floats", () => {
      expect(toPaise("1,200.50")).toBe(120050);
      expect(toPaise("₹19.99")).toBe(1999);
      expect(toPaise("-50")).toBe(-5000);
    });
    test("invalid input is null", () => {
      expect(toPaise("12.345")).toBeNull();
      expect(toPaise("")).toBeNull();
      expect(toPaise("abc")).toBeNull();
    });
  });
});
