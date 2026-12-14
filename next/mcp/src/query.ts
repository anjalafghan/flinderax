// Ad hoc questions over everything the person owns: `GET /api/export` loaded into an in-memory
// SQLite database, queried read-only. The export already leaves out what this person must not see
// (sealed surprises, the partner's quiet marks and money, secret columns), so nothing here filters
// by privacy; it only masks long digit runs (account and card numbers in bank texts) and keeps the
// database from being written or reaching anything outside itself. Rules the planner computes
// (safe-to-spend, forecast, reconcile, the reward score) are not rows: use their own tools.
import { Database } from "bun:sqlite";
import { z } from "zod";
import type { JoyClient } from "./client.ts";
import { maskDigits, shortHash } from "./inbox.ts";
import { BOTH, tool, type Ctx } from "./register.ts";

type Row = Record<string, unknown>;
interface Export {
  exported_on?: string;
  data?: Record<string, unknown>;
}

export interface Loaded {
  db: Database;
  exportedOn: string;
  loadedAt: number;
  /** Every table of the export, with its row count; empty ones have no columns and are not created. */
  tables: { name: string; rows: number; columns: string[] }[];
}

/** Keys are kept apart from values: masking an id would break joins. */
const isKey = (column: string) => column === "id" || column.endsWith("_id") || column.endsWith("_key");

/** The export's Dates tables sit under `data.dates`; they become `dates_<name>` (`dates.dates` is `dates_history`). */
const datesName = (key: string) => (key === "dates" ? "dates_history" : `dates_${key}`);

const quote = (name: string) => `"${name.replaceAll('"', '""')}"`;

function cell(column: string, v: unknown): string | number | null {
  if (v === null || v === undefined) return null;
  if (typeof v === "number") return v;
  if (typeof v === "boolean") return v ? 1 : 0;
  const s = typeof v === "string" ? v : JSON.stringify(v);
  return isKey(column) ? s : maskDigits(s);
}

/** Builds the database from one export. Pure apart from SQLite: testable without a server. */
export function load(exp: Export, now = Date.now()): Loaded {
  const db = new Database(":memory:");
  const sources: [string, Row[]][] = [];
  for (const [key, value] of Object.entries(exp.data ?? {})) {
    if (Array.isArray(value)) sources.push([key, value as Row[]]);
    else if (key === "dates" && value && typeof value === "object")
      for (const [k, v] of Object.entries(value)) if (Array.isArray(v)) sources.push([datesName(k), v as Row[]]);
  }
  const tables: Loaded["tables"] = [];
  db.transaction(() => {
    for (const [name, rows] of sources) {
      const columns: string[] = [];
      const seen = new Set<string>();
      for (const r of rows) for (const c of Object.keys(r)) if (!seen.has(c)) (seen.add(c), columns.push(c));
      tables.push({ name, rows: rows.length, columns });
      if (columns.length === 0) continue;
      db.run(`CREATE TABLE ${quote(name)} (${columns.map(quote).join(", ")})`);
      const insert = db.prepare(
        `INSERT INTO ${quote(name)} VALUES (${columns.map(() => "?").join(", ")})`,
      );
      for (const r of rows) insert.run(...columns.map((c) => cell(c, r[c])));
      insert.finalize();
    }
  })();
  db.run("PRAGMA query_only = ON");
  return { db, exportedOn: exp.exported_on ?? "", loadedAt: now, tables };
}

/** Why `sql` may not run, or null. One SELECT (or WITH … SELECT); nothing that attaches a file,
 * changes settings, or could loop forever (no recursive CTE: the connector is single-threaded). */
export function refuse(sql: string): string | null {
  const bare = sql
    .replace(/'(?:[^']|'')*'/g, "''")
    .replace(/--[^\n]*/g, " ")
    .replace(/\/\*[\s\S]*?\*\//g, " ")
    .trim()
    .replace(/;\s*$/, "");
  if (!/^(select|with)\b/i.test(bare)) return "Only a SELECT (or WITH … SELECT) can run.";
  if (bare.includes(";")) return "One statement at a time.";
  const bad = /\b(recursive|attach|detach|pragma|vacuum|load_extension|readfile|writefile)\b/i.exec(bare);
  if (bad) return `${bad[1].toUpperCase()} is not allowed here.`;
  return null;
}

export function run(loaded: Loaded, sql: string, limit = 200) {
  const why = refuse(sql);
  if (why) throw new Error(why);
  const stmt = loaded.db.prepare(sql.trim().replace(/;\s*$/, ""));
  try {
    const rows: unknown[][] = [];
    let truncated = false;
    for (const r of stmt.iterate() as IterableIterator<Row>) {
      if (rows.length === limit) {
        truncated = true;
        break;
      }
      rows.push(Object.values(r));
    }
    return { columns: stmt.columnNames, rows, row_count: rows.length, truncated, data_as_of: loaded.exportedOn };
  } finally {
    stmt.finalize();
  }
}

/** The result as JSON with one row per line: pretty-printing puts every cell on a line of its own. */
export function compact(r: ReturnType<typeof run>): string {
  const rows = r.rows.map((x) => JSON.stringify(x)).join(",\n");
  return `{"columns":${JSON.stringify(r.columns)},"row_count":${r.row_count},"truncated":${r.truncated},"data_as_of":${JSON.stringify(r.data_as_of)},"rows":[\n${rows}\n]}`;
}

export const NOTES = [
  "Amounts are integer paise (100 paise = 1 rupee); *_paise and the Dates cost columns (est_cost, actual_cost, cab_*) too. Divide by 100.0 only for display.",
  "Money tables (no prefix) are yours alone. dates_* tables are your couple's Dates data: dates_slips are the jar's ideas (joy_activities), dates_history the kept or planned dates (joy_history), dates_peeks the slips put back.",
  "Dates are text: occurred_on 'YYYY-MM-DD', start_month/end_month/first_month 'YYYY-MM'. Dates timestamps (picked_at, planned_at, confirmed_at) are unix seconds: date(planned_at, 'unixepoch').",
  "transactions: direction 'debit' (out) or 'credit' (in); category 'uncategorized' when untagged; category_locked = 1 is a hand correction; source sms, email, paste or manual; raw_text is the bank text (long numbers masked).",
  "commitments: frequency 'monthly' with every_months 1-11 from first_month (every_months 4 = every four months), or 'yearly' in due_month. active = 1 is live; start_month/end_month bound it.",
  "dates_history: outcome 'did_it' (kept; it happened only once its day, planned_at or picked_at, has passed), 'cancelled', or 'skipped' (an older put-back, not a date: leave it out of counts and costs). rating 1-5. from_savings = 1 was paid from the Dates jar. A surprise still sealed for you is not in these tables.",
  "Safe-to-spend, the forecast, reconcile and the reward score are computed by joy's planner, not stored: use money_summary, money_forecast, money_reconcile, rewards_fund for those.",
];

const TTL_MS = 5 * 60_000;
const MAX_CACHED = 4;
const cache = new Map<string, Promise<Loaded>>();

/** One loaded copy per person (keyed by a hash of who the client reads as), kept for five minutes. */
export async function loaded(client: JoyClient, fresh = false, now = Date.now()): Promise<Loaded> {
  const key = await shortHash(client.identity);
  const hit = cache.get(key);
  if (hit && !fresh) {
    const l = await hit.catch(() => null);
    if (l && now - l.loadedAt < TTL_MS) return l;
  }
  if (hit) cache.delete(key);
  const next = client.get("/api/export").then((e) => load(e as Export, now));
  next.catch(() => cache.delete(key));
  cache.set(key, next);
  while (cache.size > MAX_CACHED) {
    const oldest = cache.keys().next().value!;
    cache.get(oldest)!.then((l) => l.db.close(), () => undefined);
    cache.delete(oldest);
  }
  return next;
}

export function registerQuery(ctx: Ctx) {
  // The export needs both read scopes (src/app.rs), so the tools do too.
  tool(
    ctx,
    "query_schema",
    {
      scopes: BOTH,
      fallback: "Could not load your data.",
      description:
        "The tables `query` can read: everything you own in joy (money, people, health, rewards, and your couple's Dates data), with row counts, columns and notes on what the columns mean. Pass table for three sample rows of one. fresh: true reloads (data is cached for five minutes). Read-only.",
      input: { table: z.string().min(1).max(80).optional(), fresh: z.boolean().optional() },
    },
    async ({ table, fresh }: { table?: string; fresh?: boolean }) => {
      const l = await loaded(ctx.client, !!fresh);
      if (table) {
        const t = l.tables.find((x) => x.name === table);
        if (!t) return `No table ${table}. Call query_schema without table for the list.`;
        if (t.columns.length === 0) return { ...t, sample: [] };
        return { ...t, sample: run(l, `SELECT * FROM ${quote(t.name)} LIMIT 3`).rows };
      }
      return {
        data_as_of: l.exportedOn,
        notes: NOTES,
        tables: l.tables.map((t) => (t.rows ? t : { name: t.name, rows: 0, columns: "(empty)" })),
      };
    },
  );

  tool(
    ctx,
    "query",
    {
      scopes: BOTH,
      fallback: "Could not run that query.",
      description:
        "Run one read-only SQLite SELECT over everything you own in joy (call query_schema first for the tables and what the columns mean). Use it for any question the other tools don't answer directly: spend by payee or month, trends, first-time payees, what dates cost against the budget, and so on. Sums are exact in integer paise. Answers columns and rows (at most limit, default 200; truncated says there were more). Long digit runs in text are masked. A sealed surprise is never in the data. The planner's figures (safe-to-spend, forecast) are not stored: use their tools.",
      input: {
        sql: z.string().min(1).max(8000),
        limit: z.number().int().min(1).max(2000).optional(),
        fresh: z.boolean().optional(),
      },
    },
    async ({ sql, limit, fresh }: { sql: string; limit?: number; fresh?: boolean }) => {
      const why = refuse(sql);
      if (why) throw new Error(why);
      return compact(run(await loaded(ctx.client, !!fresh), sql, limit ?? 200));
    },
  );
}
