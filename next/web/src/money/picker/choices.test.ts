import { describe, expect, test } from "bun:test";

import type { AnswerKind, Choices } from "@/services/generated";
import { bankChoices, fromPart, guess, guessFrom, pickKind, potWords, saidText, step1, step2, toAnswer, toWrite } from "./choices";

const c: Choices = {
  kinds: ["want", "want_from_savings", "need", "invested", "moved_to_spending", "myself"],
  want_goals: [{ id: "shoes", name: "Shoes" }],
  need_goals: [{ id: "em", name: "Emergency" }],
  bills: [{ id: "ins", name: "Insurance" }],
  spending_account: "HDFC",
  split: true,
};
const t = { txn_id: "t1", category: "food", amount_paise: 245_000 };

describe("step1 (S5-R7)", () => {
  test("a Kotak question: From savings first, Split last", () => {
    expect(step1("reserve", c)).toEqual(["savings", "myself", "date", "goal", "bill", "saved", "split"]);
    expect(step1("reserve", null)).toEqual(["savings", "myself", "date", "goal", "bill", "saved", "split"]);
  });

  test("an HDFC or card row: no From savings and no Split", () => {
    expect(step1("bank", null)).toEqual(["myself", "date", "goal", "bill", "saved"]);
  });

  test("a pot with nothing to pick from is left out", () => {
    expect(step1("reserve", { ...c, want_goals: [], need_goals: [], bills: [] })).toEqual(["savings", "myself", "date", "saved", "split"]);
    // Money from before offers no Just spending (M-5) and no split when the server says so.
    expect(step1("reserve", { ...c, kinds: ["want_from_savings", "invested"], split: false })).toEqual(["savings", "date", "goal", "bill", "saved"]);
    expect(step1("bank", { ...c, bills: [], want_goals: [] })).toEqual(["myself", "date", "goal", "saved"]);
  });
});

describe("guess (S5-R9)", () => {
  test("a DATE note is a date, a Kotak row is From savings, anything else is Just spending", () => {
    expect(guess("bank", "DATE dinner Bastian")).toBe("date");
    expect(guess("bank", "date")).toBe("date");
    expect(guess("reserve", null)).toBe("savings");
    expect(guess("bank", "Swiggy")).toBe("myself");
    expect(guess("bank", "Dated Cafe")).toBe("myself");
    expect(guess("bank", null)).toBe("myself");
  });

  test("the note or the merchant may carry the word", () => {
    expect(guessFrom("bank", null, "DATE FOOD")).toBe("date");
    expect(guessFrom("reserve", "Date night", "Cafe")).toBe("date");
    expect(guessFrom("bank", "cab", "Uber")).toBe("myself");
    expect(guessFrom("reserve", undefined, null)).toBe("savings");
  });
});

describe("step2", () => {
  test("a bill offers Not one in particular on a Kotak question only (Minor 2)", () => {
    expect(step2("bill", c, [])).toContainEqual({ value: "need:", label: "Not one in particular" });
    expect(step2("bill", c, [])[0]).toEqual({ value: "bill:ins", label: "Insurance" });
    expect(step2("bill", c, [], "bank")).toEqual([{ value: "bill:ins", label: "Insurance" }]);
  });

  test("goals name an envelope or a goal; saved names how", () => {
    expect(step2("goal", c, [])).toEqual([
      { value: "want:shoes", label: "Shoes" },
      { value: "need:em", label: "Emergency" },
    ]);
    expect(step2("goal", null, [{ id: "g", name: "G" }])).toEqual([{ value: "need:g", label: "G" }]);
    expect(step2("saved", c, [])).toEqual([
      { value: "invested", label: "Invested" },
      { value: "moved", label: "Money moved to HDFC" },
    ]);
    expect(step2("saved", { ...c, kinds: ["invested"] }, [])).toEqual([{ value: "invested", label: "Invested" }]);
    expect(step2("saved", null, [], "bank").map((o) => o.value)).toEqual(["investments", "transfer"]);
    expect(step2("savings", c, [])).toEqual([]);
    expect(step2("myself", c, [], "bank")).toEqual([]);
  });

  test("how each is finished", () => {
    expect(pickKind("myself", "bank", [])).toBe("chips");
    expect(pickKind("myself", "reserve", [])).toBe("none");
    expect(pickKind("goal", "reserve", step2("goal", c))).toBe("list");
    expect(pickKind("saved", "reserve", step2("saved", { ...c, kinds: ["invested"] }))).toBe("none");
    expect(pickKind("saved", "bank", step2("saved", null, [], "bank"))).toBe("list");
    expect(pickKind("date", "bank", [])).toBe("none");
  });
});

describe("toAnswer (a Kotak question)", () => {
  const a = (kind: AnswerKind, goal_id: string | null = null, commitment_id: string | null = null) => ({ kind, amount_paise: 100, goal_id, commitment_id });
  test("From savings and A date are spent from savings; Just spending is myself", () => {
    expect(toAnswer("savings", "", 100)).toEqual(a("want_from_savings"));
    expect(toAnswer("date", "", 100)).toEqual(a("want_from_savings"));
    expect(toAnswer("myself", "", 100)).toEqual(a("myself"));
  });

  test("a goal, a bill, Not one in particular, invested, moved", () => {
    expect(toAnswer("goal", "want:shoes", 100)).toEqual(a("want", "shoes"));
    expect(toAnswer("goal", "need:em", 100)).toEqual(a("need", "em"));
    expect(toAnswer("bill", "bill:ins", 100)).toEqual(a("need", null, "ins"));
    expect(toAnswer("bill", "need:", 100)).toEqual({ kind: "need", amount_paise: 100, goal_id: null, commitment_id: null });
    expect(toAnswer("saved", "invested", 100)).toEqual(a("invested"));
    expect(toAnswer("saved", "moved", 100)).toEqual(a("moved_to_spending"));
  });

  test("a stored part reads back as the same pot and pick", () => {
    for (const [pot, pick] of [["savings", ""], ["myself", ""], ["goal", "want:shoes"], ["goal", "need:em"], ["bill", "bill:ins"], ["bill", "need:"], ["saved", "invested"], ["saved", "moved"]] as const) {
      expect(fromPart(toAnswer(pot, pick, 100))).toEqual({ pot, pick });
    }
  });
});

describe("toWrite (a bank row, S5-R8)", () => {
  test("Just spending, a date, a bill and saved file the row under a category", () => {
    expect(toWrite("myself", "groceries", t)).toEqual({ route: "update", body: { txn_id: "t1", category: "groceries" } });
    expect(toWrite("myself", "", t)).toEqual({ route: "update", body: { txn_id: "t1", category: "food" } });
    expect(toWrite("date", "", t)).toEqual({ route: "update", body: { txn_id: "t1", category: "dates" } });
    expect(toWrite("bill", "bill:office_travel", t)).toEqual({ route: "update", body: { txn_id: "t1", category: "office_travel" } });
    expect(toWrite("saved", "investments", t)).toEqual({ route: "update", body: { txn_id: "t1", category: "investments" } });
    expect(toWrite("saved", "transfer", t)).toEqual({ route: "update", body: { txn_id: "t1", category: "transfer" } });
  });

  test("a goal buys an envelope from the spending account, or marks a goal bought", () => {
    expect(toWrite("goal", "want:shoes", t)).toEqual({ route: "envelope", body: { goal_id: "shoes", price_paise: 245_000, paid_from: { from: "spending" } } });
    expect(toWrite("goal", "need:em", t)).toEqual({ route: "goal", body: { goal_id: "em" } });
  });
});

describe("words", () => {
  test("the pots in the owner's words, and none says want or need", () => {
    const pots = ["savings", "myself", "date", "goal", "bill", "saved", "split"] as const;
    expect(pots.map(potWords)).toEqual(["From savings", "Just spending", "A date", "A goal", "A bill or fixed payment", "Saved or invested", "Split"]);
    const labels = [...pots.map(potWords), ...step2("goal", c).map((o) => o.label), ...step2("bill", c).map((o) => o.label), ...step2("saved", c).map((o) => o.label)];
    for (const l of [...labels, ...step2("saved", null, [], "bank").map((o) => o.label)]) expect(l).not.toMatch(/\bwants?\b|\bneeds?\b/i);
  });

  test("an answer reads in the same words", () => {
    const one = (kind: string, category = "uncategorized", goal_id: string | null = null, commitment_id: string | null = null) =>
      saidText({ category, choices: c, parts: [{ kind: kind as never, amount_paise: 238_000, goal_id, commitment_id }] });
    expect(one("want_from_savings")).toBe("From savings ₹2,380");
    expect(one("want_from_savings", "dates")).toBe("A date ₹2,380");
    expect(one("myself")).toBe("Just spending ₹2,380");
    expect(one("need", "uncategorized", null, "ins")).toBe("Insurance ₹2,380");
    expect(one("need")).toBe("A bill or fixed payment ₹2,380");
    expect(one("want", "uncategorized", "shoes")).toBe("Bought Shoes ₹2,380");
    expect(one("moved_to_spending")).toBe("Money moved to HDFC ₹2,380");
    expect(one("invested")).toBe("Invested ₹2,380");
  });
});

describe("bankChoices (final review I-2)", () => {
  const goals = [
    { id: "shoes", name: "Shoes", bucket: "wants" },
    { id: "em", name: "Emergency", bucket: "needs" },
  ];
  const fixed = [{ label: "Insurance", category: "insurance", active: true }];

  test("a bank row offers only want goals: a need goal bought from HDFC or a card would count the money twice", () => {
    const b = bankChoices(goals, fixed);
    expect(b.need_goals).toEqual([]);
    expect(step2("goal", b, [], "bank")).toEqual([{ value: "want:shoes", label: "Shoes" }]);
    expect(step1("bank", b)).toContain("goal");
  });

  test("with only need goals, a bank row offers no goal at all", () => {
    const b = bankChoices([goals[1]!], fixed);
    expect(step1("bank", b)).not.toContain("goal");
  });
});
