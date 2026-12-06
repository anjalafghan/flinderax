import { describe, expect, test } from "bun:test";
import { DATED_AMOUNT_ERROR, cardFieldsError, checkDatedAmount } from "@/utils/validate";

describe("an income or fixed payment as typed", () => {
  test("a name, a positive amount and a day come back ready to send, in paise", () => {
    expect(checkDatedAmount({ label: "  Rent ", amount: "₹25,000.50", day: "5" })).toEqual({
      ok: true,
      label: "Rent",
      amount_paise: 2_500_050,
      day_of_month: 5,
    });
  });

  test("a blank name, a zero or negative or unreadable amount, or a bad day is refused with one message", () => {
    for (const f of [
      { label: " ", amount: "100", day: "1" },
      { label: "Rent", amount: "0", day: "1" },
      { label: "Rent", amount: "-5", day: "1" },
      { label: "Rent", amount: "abc", day: "1" },
      { label: "Rent", amount: "100", day: "" },
      { label: "Rent", amount: "100", day: "32" },
      { label: "Rent", amount: "100", day: "1.5" },
    ]) {
      expect(checkDatedAmount(f)).toEqual({ ok: false, error: DATED_AMOUNT_ERROR });
    }
  });
});

describe("a card's statement day, due day and limit", () => {
  test("blank fields are fine: nothing is set", () => {
    expect(cardFieldsError({ statementDay: "", dueDay: " ", creditLimit: "" })).toBeNull();
  });

  test("days 1 to 31 and an amount are fine", () => {
    expect(cardFieldsError({ statementDay: "1", dueDay: "31", creditLimit: "1,00,000" })).toBeNull();
  });

  test("a day out of range is named", () => {
    expect(cardFieldsError({ statementDay: "0", dueDay: "", creditLimit: "" })).toBe(
      "Statement day and due day must be between 1 and 31",
    );
    expect(cardFieldsError({ statementDay: "", dueDay: "40", creditLimit: "" })).toBe(
      "Statement day and due day must be between 1 and 31",
    );
  });

  test("a limit that is not an amount is named, after the days", () => {
    expect(cardFieldsError({ statementDay: "3", dueDay: "20", creditLimit: "lots" })).toBe(
      "Credit limit must be an amount",
    );
    expect(cardFieldsError({ statementDay: "99", dueDay: "", creditLimit: "lots" })).toBe(
      "Statement day and due day must be between 1 and 31",
    );
  });
});
