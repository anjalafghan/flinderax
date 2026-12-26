// Fixed payments and card bills through the connector (payments model, S6-R1): add or change a
// payment (want or need, who pays it, when it ends, a pause, switched off or on), end one without
// deleting it, delete one, set a
// card's statement and due days, and read a card bill's split. Every write needs "Change money"
// (money:write) and is keyed, so a retry is done once; the server audits it.
import { z } from "zod";
import { JoyError } from "./client.ts";
import { shortHash } from "./inbox.ts";
import { MONEY, tool, type Ctx } from "./register.ts";

const WRITE = ["money:write"];
const ym = z.string().regex(/^\d{4}-\d{2}$/);

/** This month in India (`2026-12`). */
export const thisMonth = (now: Date) => new Date(now.getTime() + 330 * 60_000).toISOString().slice(0, 7);

interface Stored {
  commitment_id: string;
  label: string;
  amount_paise: number;
  day_of_month: number;
  account_id: string | null;
  category: string;
  bucket: string;
  frequency: string;
  due_month: number | null;
  every_months: number;
  first_month: string | null;
  to_account_id: string | null;
  active: boolean;
  start_month: string | null;
  end_month: string | null;
  spread: boolean;
  card_id: string | null;
  paused_until: string | null;
}

/** The update body that changes nothing: every field as stored. */
const asStored = (s: Stored) => ({
  commitment_id: s.commitment_id,
  label: s.label,
  amount_paise: s.amount_paise,
  day_of_month: s.day_of_month,
  account_id: s.account_id,
  category: s.category,
  bucket: s.bucket,
  frequency: s.frequency,
  due_month: s.due_month,
  every_months: s.every_months,
  first_month: s.first_month,
  to_account_id: s.to_account_id,
  active: s.active,
  start_month: s.start_month,
  end_month: s.end_month,
  spread: s.spread,
  card_id: s.card_id ?? "",
  paused_until: s.paused_until ?? "",
});

export function registerPayments(ctx: Ctx) {
  const { client } = ctx;

  const stored = async (id: string): Promise<Stored> => {
    const all = (await client.get("/api/plan/commitment/list")) as Stored[];
    const s = all.find((c) => c.commitment_id === id);
    if (!s) throw new JoyError(`No fixed payment ${id}.`);
    return s;
  };

  tool(
    ctx,
    "money_payment_save",
    {
      scopes: WRITE,
      write: true,
      fallback: "Could not save that fixed payment.",
      description:
        "Add a fixed payment, or change one (give commitment_id from money_summary or the payments list; what you leave out stays). amount_rupees as typed ('3,815'); bucket: needs, wants or savings (a card EMI is savings, paid by its card); category as the app files it (a card-paid want's swipes of that category pay it down); paid by an account (paid_by_account_id) or a card (paid_by_card_id, monthly payments only), not both; spread true for a budget paid in bits through the month by debits of its category (office travel; monthly only); end_month '2027-01' is its last payment; paused_until '2027-01' counts nothing through that month ('' clears); active false switches it off (the list shows it Paused, nothing is kept for it), true back on. add_anyway true only when joy said it is already here and the person says both are real. Ask the person first.",
      input: {
        commitment_id: z.string().min(1).max(80).optional(),
        label: z.string().min(1).max(80).optional(),
        amount_rupees: z.string().min(1).max(24).optional(),
        bucket: z.enum(["needs", "wants", "savings"]).optional(),
        category: z.string().min(1).max(40).optional(),
        frequency: z.enum(["monthly", "yearly"]).optional(),
        day: z.number().int().min(1).max(31).optional(),
        paid_by_account_id: z.string().min(1).max(80).optional(),
        paid_by_card_id: z.string().min(1).max(80).optional(),
        end_month: ym.optional(),
        paused_until: z.union([ym, z.literal("")]).optional(),
        spread: z.boolean().optional(),
        active: z.boolean().optional(),
        add_anyway: z.boolean().optional(),
      },
    },
    async (a: {
      commitment_id?: string;
      label?: string;
      amount_rupees?: string;
      bucket?: string;
      category?: string;
      frequency?: string;
      day?: number;
      paid_by_account_id?: string;
      paid_by_card_id?: string;
      end_month?: string;
      paused_until?: string;
      spread?: boolean;
      active?: boolean;
      add_anyway?: boolean;
    }) => {
      if (a.paid_by_account_id && a.paid_by_card_id) throw new JoyError("A payment is paid by an account or a card, not both.");
      const change: Record<string, unknown> = {};
      if (a.label !== undefined) change.label = a.label;
      // As typed: the server turns the rupees into paise.
      if (a.amount_rupees !== undefined) change.amount = a.amount_rupees;
      if (a.day !== undefined) change.day_of_month = a.day;
      if (a.bucket !== undefined) change.bucket = a.bucket;
      if (a.category !== undefined) change.category = a.category;
      if (a.frequency !== undefined) change.frequency = a.frequency;
      if (a.paid_by_card_id) change.card_id = a.paid_by_card_id;
      if (a.paid_by_account_id) {
        change.account_id = a.paid_by_account_id;
        change.card_id = "";
      }
      if (a.end_month !== undefined) change.end_month = a.end_month;
      if (a.paused_until !== undefined) change.paused_until = a.paused_until;
      if (a.spread !== undefined) change.spread = a.spread;
      if (a.active !== undefined) change.active = a.active;

      if (a.commitment_id) {
        const { amount_paise, ...kept } = asStored(await stored(a.commitment_id));
        // A new amount stands in for the stored one (the server takes one of them).
        const body = { ...kept, ...(change.amount === undefined ? { amount_paise } : {}), ...change };
        await client.post("/api/plan/commitment/update", body, `mcp-payment:${crypto.randomUUID()}`, a.add_anyway);
        return `Saved ${body.label}.`;
      }
      for (const [k, name] of [["label", "label"], ["amount", "amount_rupees"], ["day_of_month", "day"]] as const)
        if (change[k] === undefined) throw new JoyError(`A new payment needs ${name}.`);
      // Keyed by what it adds, so a retry of the same call adds one (m6).
      const add = async (key: string) => (await client.post("/api/plan/commitment/create", change, `mcp-payment-new:${key}`, a.add_anyway)) as { id?: string };
      let res = await add(await shortHash(JSON.stringify(change) + (a.add_anyway ? "|anyway" : "")));
      // The same payment added, deleted and added again: the key answers with the deleted one, so add it afresh.
      const here = (await client.get("/api/plan/commitment/list")) as Stored[];
      if (res.id && !here.some((c) => c.commitment_id === res.id)) res = await add(crypto.randomUUID());
      return `Added ${String(change.label)}${res.id ? ` (${res.id})` : ""}.`;
    },
  );

  tool(
    ctx,
    "money_payment_end",
    {
      scopes: WRITE,
      write: true,
      fallback: "Could not end that fixed payment.",
      description: "End a fixed payment: this month is its last; nothing is deleted and its history stays. Ask the person first.",
      input: { commitment_id: z.string().min(1).max(80) },
    },
    async ({ commitment_id }: { commitment_id: string }) => {
      const s = await stored(commitment_id);
      const end = thisMonth(new Date());
      // Not keyed by its arguments: ended, taken up again, then ended must apply the third time.
      await client.post("/api/plan/commitment/update", { ...asStored(s), end_month: end }, `mcp-payment-end:${crypto.randomUUID()}`);
      return `${s.label} ends after ${end}.`;
    },
  );

  tool(
    ctx,
    "money_payment_delete",
    {
      scopes: WRITE,
      write: true,
      destructive: true,
      fallback: "Could not delete that fixed payment.",
      description:
        "Delete a fixed payment for good (commitment_id from the payments list). For one that is over, prefer money_payment_end, which keeps its history; delete is for a duplicate or one switched off and replaced. Ask the person first.",
      input: { commitment_id: z.string().min(1).max(80) },
    },
    async ({ commitment_id }: { commitment_id: string }) => {
      const s = await stored(commitment_id);
      await client.post("/api/plan/commitment/delete", { id: commitment_id }, `mcp-payment-delete:${commitment_id}`);
      return `Deleted ${s.label}.`;
    },
  );

  tool(
    ctx,
    "money_card_days",
    {
      scopes: WRITE,
      write: true,
      fallback: "Could not set the card's days.",
      description: "Set a card's statement day and due day (1-31; a card_id from money_cards). They split its bill into the EMI part and card spending. Ask the person first.",
      input: {
        card_id: z.string().min(1).max(80),
        statement_day: z.number().int().min(1).max(31),
        due_day: z.number().int().min(1).max(31),
      },
    },
    async ({ card_id, statement_day, due_day }: { card_id: string; statement_day: number; due_day: number }) => {
      const c = (await client.post("/api/card/get_card", { card_id }, `mcp-read:${crypto.randomUUID()}`)) as Record<string, unknown>;
      const body = {
        card_id,
        card_name: c.card_name,
        card_bank: c.card_bank,
        card_primary_color: c.card_primary_color,
        card_secondary_color: c.card_secondary_color,
        last_4_digits: c.last_4_digits,
        statement_day,
        due_day,
        credit_limit_paise: c.credit_limit_paise,
        pay_from_account_id: c.pay_from_account_id,
      };
      // Not keyed by its arguments: 5 and 20, then 6 and 21, then 5 and 20 again must apply the third time.
      await client.post("/api/card/update", body, `mcp-card-days:${crypto.randomUUID()}`);
      return `${String(c.card_name)}: statement on the ${statement_day}, due on the ${due_day}.`;
    },
  );

  tool(
    ctx,
    "money_card_bill",
    {
      scopes: MONEY,
      description:
        "One card's bill, split: total due, the EMI part (already held in the account that pays the card), the card spending still to move there, and the due date. bill_split is null until the card has its statement and due days (money_card_days). Amounts in paise.",
      input: { card_id: z.string().min(1).max(80) },
    },
    async ({ card_id }: { card_id: string }) => {
      const b = (await client.post("/api/card/breakdown", { card_id }, `mcp-read:${crypto.randomUUID()}`)) as { name?: string; bill_split?: unknown };
      return { card: b.name ?? card_id, bill_split: b.bill_split ?? null };
    },
  );
}
