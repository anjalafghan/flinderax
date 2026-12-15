// The "what was it?" picker's logic, pure (S5-R7 to S5-R9). One list of pots for every place money
// leaves from; where it left from decides which are offered and what each one writes:
//   reserve (Kotak) questions answer through `POST /api/money/questions/answer` (`toAnswer`);
//   bank rows (HDFC, cards) go to the routes that already exist (`toWrite`).
import type { AnswerPart, Choice, Choices, PaidFrom, TxnRow, UpdateTxn } from "@/services/generated";
import { inr } from "../format";

/** Where the money left from. A card row is "bank". */
export type Source = "reserve" | "bank";
export type Pot = "savings" | "myself" | "date" | "goal" | "bill" | "saved" | "split";
export type Option = { value: string; label: string };

/** "From savings", "Just spending", "A date", "A goal", "A bill or fixed payment", "Saved or invested", "Split". */
export function potWords(pot: Pot): string {
  switch (pot) {
    case "savings":
      return "From savings";
    case "myself":
      return "Just spending";
    case "date":
      return "A date";
    case "goal":
      return "A goal";
    case "bill":
      return "A bill or fixed payment";
    case "saved":
      return "Saved or invested";
    case "split":
      return "Split";
  }
}

const has = (c: Choices, k: Choices["kinds"][number]) => c.kinds.includes(k);

/**
 * The pots offered, in S5-R7's order. Kotak: From savings, Just spending, A date, A goal, A bill or
 * fixed payment, Saved or invested, Split. HDFC and card rows: Just spending, A date, A goal, A bill or
 * fixed payment, Saved or invested (a bank row has one category, so no Split; the money didn't leave
 * savings, so no From savings). With `c` (what the server offers, or for a bank row the lists it was
 * built from) a pot with nothing to pick from is left out.
 */
export function step1(source: Source, c: Choices | null): Pot[] {
  const out: Pot[] = [];
  const reserve = source === "reserve";
  if (reserve && (!c || has(c, "want_from_savings"))) out.push("savings");
  if (!reserve || !c || has(c, "myself")) out.push("myself");
  if (!reserve || !c || has(c, "want_from_savings")) out.push("date");
  if (!c || c.want_goals.length > 0 || c.need_goals.length > 0) out.push("goal");
  if (!c || c.bills.length > 0) out.push("bill");
  if (!c || !reserve || has(c, "invested") || has(c, "moved_to_spending")) out.push("saved");
  if (reserve && (!c || c.split)) out.push("split");
  return out;
}

/** A note or merchant whose first word is "date" is a date; a Kotak row is From savings; anything else Just spending (S5-R9). */
export function guess(source: Source, text: string | null): Pot {
  if (text && /^\s*date\b/i.test(text)) return "date";
  return source === "reserve" ? "savings" : "myself";
}

/** The guess from several texts (the note, then the merchant): a "DATE…" in any of them wins. */
export function guessFrom(source: Source, ...texts: (string | null | undefined)[]): Pot {
  for (const t of texts) if (guess(source, t ?? null) === "date") return "date";
  return guess(source, null);
}

/**
 * What a pot may name. Goal: `want:<id>` (an envelope) or `need:<id>`. Bill: `bill:<id>` and, for a
 * Kotak withdrawal, "Not one in particular" (`need:`, Minor 2); on a bank row the id is the payment's
 * category (it is filed under it). Saved or invested: Invested, and for Kotak the money moved to the
 * spending account (PF-I8). Others name nothing. `goals` stands in for `c` when there is none.
 */
export function step2(pot: Pot, c: Choices | null, goals: Choice[] = [], source: Source = "reserve"): Option[] {
  switch (pot) {
    case "goal":
      return c
        ? [...c.want_goals.map((g) => ({ value: `want:${g.id}`, label: g.name })), ...c.need_goals.map((g) => ({ value: `need:${g.id}`, label: g.name }))]
        : goals.map((g) => ({ value: `need:${g.id}`, label: g.name }));
    case "bill": {
      const list = (c?.bills ?? []).map((b) => ({ value: `bill:${b.id}`, label: b.name }));
      return source === "reserve" ? [...list, { value: "need:", label: "Not one in particular" }] : list;
    }
    case "saved":
      if (source === "bank")
        return [
          { value: "investments", label: "Invested" },
          { value: "transfer", label: "Moved between my accounts" },
        ];
      return [
        ...(!c || has(c, "invested") ? [{ value: "invested", label: "Invested" }] : []),
        ...(!c || has(c, "moved_to_spending") ? [{ value: "moved", label: `Money moved to ${c?.spending_account ?? "spending"}` }] : []),
      ];
    default:
      return [];
  }
}

/** How a pot is finished: with one tap, from a list, or (Just spending on a bank row) with a category chip. */
export function pickKind(pot: Pot, source: Source, options: Option[]): "none" | "list" | "chips" {
  if (pot === "myself" && source === "bank") return "chips";
  if (pot === "goal" || pot === "bill") return options.length > 0 ? "list" : "none";
  if (pot === "saved") return options.length > 1 ? "list" : "none";
  return "none";
}

const part = (kind: AnswerPart["kind"], amount_paise: number, goal_id: string | null = null, commitment_id: string | null = null): AnswerPart => ({ kind, amount_paise, goal_id, commitment_id });
const idOf = (pick: string) => pick.slice(pick.indexOf(":") + 1);

/** A Kotak answer's part. From savings and A date are both spent from savings (the date is filed under Dates by the caller). */
export function toAnswer(pot: Pot, pick: string, amount_paise: number): AnswerPart {
  switch (pot) {
    case "savings":
    case "date":
      return part("want_from_savings", amount_paise);
    case "myself":
      return part("myself", amount_paise);
    case "goal":
      return part(pick.startsWith("want:") ? "want" : "need", amount_paise, idOf(pick));
    case "bill":
      return pick.startsWith("bill:") ? part("need", amount_paise, null, idOf(pick)) : part("need", amount_paise);
    case "saved":
      return pick === "moved" ? part("moved_to_spending", amount_paise) : part("invested", amount_paise);
    case "split":
      throw new Error("A split is answered part by part");
  }
}

/** A bank row's write (S5-R8): a category, an envelope bought, or a goal bought. */
export type Write =
  | { route: "update"; body: UpdateTxn }
  | { route: "envelope"; body: { goal_id: string; price_paise: number; paid_from: PaidFrom } }
  | { route: "goal"; body: { goal_id: string } };

export function toWrite(pot: Pot, pick: string, t: Pick<TxnRow, "txn_id" | "category" | "amount_paise">): Write {
  const update = (category: string): Write => ({ route: "update", body: { txn_id: t.txn_id, category } });
  switch (pot) {
    case "myself":
      return update(pick || t.category);
    case "date":
      return update("dates");
    case "bill":
      return update(idOf(pick));
    case "saved":
      return update(pick || "investments");
    case "goal":
      return pick.startsWith("want:")
        ? { route: "envelope", body: { goal_id: idOf(pick), price_paise: t.amount_paise, paid_from: { from: "spending" } } }
        : { route: "goal", body: { goal_id: idOf(pick) } };
    case "savings":
    case "split":
      throw new Error("A bank row has no such choice");
  }
}

/** A stored part as a pot and its pick (a reopened answer's parts, pre-filled in the split). */
export function fromPart(p: AnswerPart): { pot: Pot; pick: string } {
  switch (p.kind) {
    case "want_from_savings":
      return { pot: "savings", pick: "" };
    case "myself":
      return { pot: "myself", pick: "" };
    case "need":
      if (p.commitment_id) return { pot: "bill", pick: `bill:${p.commitment_id}` };
      return p.goal_id ? { pot: "goal", pick: `need:${p.goal_id}` } : { pot: "bill", pick: "need:" };
    case "want":
      return { pot: "goal", pick: `want:${p.goal_id ?? ""}` };
    case "moved_to_spending":
      return { pot: "saved", pick: "moved" };
    case "invested":
      return { pot: "saved", pick: "invested" };
  }
}

/** An answer in plain words: "From savings ₹2,380", "A date ₹2,380", "Insurance ₹2,380", "Bought Want A ₹2,380". */
export function saidText(q: {
  category: string;
  parts: AnswerPart[];
  choices: Choices;
}): string {
  const name = (id: string | null, list: Choice[]) => list.find((x) => x.id === id)?.name;
  const dates = q.category === "dates" && q.parts.length === 1 && q.parts[0]!.kind === "want_from_savings";
  return q.parts
    .map((p) => {
      const words = dates
        ? potWords("date")
        : p.kind === "need" && p.commitment_id
          ? (name(p.commitment_id, q.choices.bills) ?? potWords("bill"))
          : p.kind === "want" || p.kind === "need"
            ? p.goal_id
              ? `Bought ${name(p.goal_id, [...q.choices.want_goals, ...q.choices.need_goals]) ?? "what you saved for"}`
              : potWords("bill")
            : p.kind === "moved_to_spending"
              ? `Money moved to ${q.choices.spending_account ?? "spending"}`
              : p.kind === "invested"
                ? "Invested"
                : p.kind === "myself"
                  ? potWords("myself")
                  : potWords("savings");
      return `${words} ${inr(p.amount_paise)}`;
    })
    .join(", ");
}

/**
 * What the pot lists are built from on a bank row: the want goals and the fixed payments, as `Choices`
 * (a bank row has no server question). A fixed payment's id here is its category: the row is
 * filed under it (S5-R8); two payments of one category are one choice.
 */
export function bankChoices(goals: { id: string; name: string; bucket: string }[], commitments: { label: string; category: string; active: boolean }[]): Choices {
  const seen = new Set<string>();
  const bills: Choice[] = [];
  for (const c of commitments) {
    if (!c.active || seen.has(c.category)) continue;
    seen.add(c.category);
    bills.push({ id: c.category, name: c.label });
  }
  const named = (b: string): Choice[] => goals.filter((g) => g.bucket === b).map((g) => ({ id: g.id, name: g.name }));
  // Only want goals (final review I-2): an envelope gets a take back, so the money spent from the
  // spending account comes back to it. A need goal marked bought from a bank row has none, so the
  // purchase would count against Myself while the goal's money sat free in savings. Need goals come
  // back here once they have the same take back.
  return { kinds: [], want_goals: named("wants"), need_goals: [], bills, spending_account: null, split: false };
}
