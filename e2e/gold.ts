import { type APIRequestContext } from "@playwright/test";
import { expect } from "./fixtures";

// The gold fixture (`rules::money::test_fixtures::gold`), seeded through the API: HDFC ₹35,000
// (spending) and Kotak ₹20,464 (reserve); salary on the 30th; rent, a SIP and a yearly Insurance
// paid from Kotak in January, with ₹958 already set aside for it (the spare plan's first job, applied
// while Kotak held just that); Emergency ₹19,506 and Backup ₹6,839; two Kotak debits, ₹2,380
// yesterday and ₹31,870 today, after the goal money was there (S2-R45: a withdrawal draws on the
// goals as they stood at it; the API dates goal money today). Kotak is ₹6,839 short.

export const IST = "Asia/Kolkata";
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** The day `back` days ago in India: its parts. */
export function daysAgo(back: number) {
  const d = new Date(Date.now() - back * 86_400_000);
  const [y, m, day] = new Intl.DateTimeFormat("en-CA", { timeZone: IST, year: "numeric", month: "2-digit", day: "2-digit" }).format(d).split("-").map(Number);
  const mon = MONTHS[m! - 1]!;
  return { sms: `${String(day).padStart(2, "0")}${mon}${String(y).slice(2)}`, short: `${day} ${mon}` };
}

export async function post(request: APIRequestContext, path: string, data: unknown) {
  const r = await request.post(path, { data, headers: { "X-Joy": "1" } });
  expect(r.ok(), `${path}: ${await r.text()}`).toBe(true);
  return r.json();
}

export async function seedGold(request: APIRequestContext) {
  const hdfc = (await post(request, "/api/account/create", { name: "HDFC", kind: "bank", role: "spending", last_4_digits: "1111", balance: "35,000" })).account_id;
  const kotak = (await post(request, "/api/account/create", { name: "Kotak", kind: "bank", role: "reserve", last_4_digits: "2222", balance: "958" })).account_id;
  await post(request, "/api/plan/income/create", { label: "Salary", amount_paise: 9_500_000, day_of_month: 30, account_id: hdfc });
  await post(request, "/api/plan/commitment/create", { label: "Rent", amount_paise: 2_200_000, day_of_month: 3, account_id: hdfc, category: "rent", bucket: "needs", frequency: "monthly" });
  await post(request, "/api/plan/commitment/create", { label: "SIP", amount_paise: 3_000_000, day_of_month: 7, account_id: hdfc, category: "sip", bucket: "savings", frequency: "monthly" });
  await post(request, "/api/plan/commitment/create", {
    label: "Insurance", amount_paise: 1_149_600, day_of_month: 12, account_id: kotak, category: "insurance", bucket: "needs", frequency: "yearly", due_month: 1, start_month: "2027-01",
  });
  await post(request, "/api/plan/settings/update", { spending_paise: 1_900_000, allocation_day: 2, recovery_months: 3 });
  // While Kotak holds just ₹958 it is all spare, and the spare plan sets it aside for Insurance.
  const surplus = await (await request.get("/api/plan/surplus")).json();
  expect(surplus.reserve.spare_paise).toBe(95_800);
  expect(surplus.reserve.steps[0]).toMatchObject({ kind: "bill", amount_paise: 95_800 });
  await post(request, "/api/plan/spare/apply", { spare_paise: 95_800 });
  // What Kotak holds after yesterday's ₹2,380 and before today's ₹31,870 (whose text says ₹20,464).
  await post(request, "/api/account/update_balance", { account_id: kotak, balance: "52,334" });
  const em = (await post(request, "/api/goals/create", { name: "Emergency", kind: "emergency", target_paise: 3_000_000, priority: 1, bucket: "needs" })).goal_id;
  // Only Backup can absorb the full gap. Emergency must remain protected.
  const bk = (await post(request, "/api/goals/create", { name: "Backup", kind: "custom", target_paise: 10_000_000, priority: 2, bucket: "needs" })).goal_id;
  // A want is saved for month by month until its date: a year from now.
  const inAYear = `${new Date().getFullYear() + 1}-12-01`;
  await post(request, "/api/goals/create", { name: "Want A", kind: "custom", target_paise: 1_000_000, priority: 3, bucket: "wants", target_date: inAYear });
  await post(request, "/api/goals/contribute", { goal_id: em, amount_paise: 1_950_600 });
  await post(request, "/api/goals/contribute", { goal_id: bk, amount_paise: 683_900 });
  const gift = daysAgo(1);
  const gold = daysAgo(0);
  await post(request, "/api/ingest/parse", { text: `Rs.2,380.00 debited from A/c X2222 on ${gift.sms} trf to MERCHANT A Refno 430512340101.` });
  await post(request, "/api/ingest/parse", { text: `Rs.31,870.00 debited from A/c X2222 on ${gold.sms} trf to MERCHANT B Refno 430512340102. Avl bal Rs 20,464.00` });
  return { hdfc, kotak, gold };
}

