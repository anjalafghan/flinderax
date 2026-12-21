// "Was this one date?": Dates payments grouped by day (`GET /api/dates/groups`), and the two ways to
// make them one date, both through `POST /api/dates/groups/confirm` (money-first cutover D6): a new
// hand-marked date (`dates_create_custom`), or a kept or planned one (`dates_link_transactions`).
// The server does the checking: someone else's date or payment answers 404, a kept date sealed as a
// surprise for the caller 403 (`open_row`'s documented exception; the groups never offer one), a
// payment already part of a date 409, and nothing is linked unless all of it can be (one
// transaction). A confirm needs at least one payment. Every write is keyed on its body, so asking the
// same thing twice makes one date.
import { z } from "zod";
import { shortHash } from "./inbox.ts";
import { DATES, tool, type Ctx } from "./register.ts";

interface ConfirmOut {
  history_id: number;
  total_paise: number;
  linked: number;
  replaced_cost_paise?: number | null;
}

/** Integer paise as rupees with Indian digit grouping: 125050 → "₹1,250.50", 120000 → "₹1,200". */
export function rupees(paise: number): string {
  const whole = Math.trunc(paise / 100);
  const frac = Math.abs(paise % 100);
  const grouped = whole.toLocaleString("en-IN");
  return `₹${grouped}${frac ? `.${String(frac).padStart(2, "0")}` : ""}`;
}

const payments = (n: number) => `${n} ${n === 1 ? "payment" : "payments"}`;

const groupKey = async (body: unknown) => `mcp-group:${await shortHash(JSON.stringify(body))}`;

const TXN_IDS = z.array(z.string().min(1).max(80)).min(1).max(50);

export function registerDateGroups(ctx: Ctx) {
  const { client } = ctx;

  tool(
    ctx,
    "dates_groups",
    {
      scopes: DATES,
      description:
        "\"Was this one date?\": your own Dates payments (filed dates or date_travel) of the last 60 days that no date has yet, grouped by one day or two days in a row. Each group has its days, a suggested title, its Dates payments (rows: txn_id, day, merchant, amount, source_name (the card's or account's name) and note, your own UPI note from the bank statement), card payments of a going-out kind on those days (card_rows, offered only as maybes), kept or planned dates on those days (dates, with history_id and any cost typed for them), other eligible outings (other_dates, including advance bookings, only_for_day limits the payment day when present), and total_paise. Use dates_link_transactions to add a group's payments to one of those dates, or dates_create_custom when it was a date not in the app yet. Amounts in paise. Read-only.",
    },
    () => client.get("/api/dates/groups"),
  );

  tool(
    ctx,
    "dates_create_custom",
    {
      scopes: ["dates:write"],
      write: true,
      fallback: "Could not make that date.",
      description:
        "Make a new hand-marked date from Dates payments (txn_ids from dates_groups): a title, its day (on, YYYY-MM-DD, today or before) and optionally a place. Its cost is the sum of the payments, which then count as Dates money, not personal spending. Each payment must be within 30 days before to 3 days after the day. Asking again with the same details makes one date. Ask the person first.",
      input: {
        title: z.string().min(1).max(120),
        on: z.string().regex(/^\d{4}-\d{2}-\d{2}$/),
        place: z.string().min(1).max(120).optional(),
        txn_ids: TXN_IDS,
      },
    },
    async ({ title, on, place, txn_ids }: { title: string; on: string; place?: string; txn_ids: string[] }) => {
      const body = place === undefined ? { title, on, txn_ids } : { title, on, place, txn_ids };
      const out = (await client.post("/api/dates/groups/confirm", body, await groupKey(body))) as ConfirmOut;
      return `Kept "${title}" on ${on}: ${payments(out.linked)}, ${rupees(out.total_paise)}`;
    },
  );

  tool(
    ctx,
    "dates_link_transactions",
    {
      scopes: ["dates:write"],
      write: true,
      fallback: "Could not link those payments.",
      description:
        "Add Dates payments (txn_ids from dates_groups) to a kept or planned date (history_id from dates_groups or dates_kept). The date's cost becomes the sum of its linked payments: if someone had typed a cost for it, that typed cost is replaced (the answer says so; tell the person). Each payment must be within 30 days before to 3 days after the date's day. Asking again changes nothing. Ask the person first.",
      input: { history_id: z.number().int().positive(), txn_ids: TXN_IDS },
    },
    async ({ history_id, txn_ids }: { history_id: number; txn_ids: string[] }) => {
      const body = { history_id, txn_ids };
      const out = (await client.post("/api/dates/groups/confirm", body, await groupKey(body))) as ConfirmOut;
      const replaced = out.replaced_cost_paise != null ? ` This replaces the ${rupees(out.replaced_cost_paise)} typed for it.` : "";
      return `Linked ${payments(out.linked)} to date ${out.history_id}: it now costs ${rupees(out.total_paise)}.${replaced}`;
    },
  );
}
