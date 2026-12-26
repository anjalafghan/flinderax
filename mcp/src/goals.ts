// Goals through the connector: change one (name, target, date, priority, need or want, safety
// net), put one away (the app's delete: its history stays and it can come back), and skip a pay
// period, this one or a later month's. Every write needs "Change money" (money:write) and is keyed,
// so a retry is done once; the server audits it. A goal is read back first and sent whole, so what
// a call leaves out stays as it is.
import { z } from "zod";
import { JoyError } from "./client.ts";
import { tool, type Ctx } from "./register.ts";

const WRITE = ["money:write"];
const ym = z.string().regex(/^\d{4}-\d{2}$/);
const ymd = z.string().regex(/^\d{4}-\d{2}-\d{2}$/);

/** A goal as `GET /api/goals` lists it: the fields its edit sends back. */
interface Stored {
  id: string;
  name: string;
  kind: string;
  bucket: "needs" | "wants";
  target_paise: number;
  target_date: string | null;
  priority: number;
  repeat_months: number | null;
  hold: string;
  safety_net: boolean;
  account_id: string | null;
}

export function registerGoals(ctx: Ctx) {
  const { client } = ctx;

  const stored = async (id: string): Promise<Stored> => {
    const all = ((await client.get("/api/goals")) as { goals: Stored[] }).goals;
    const g = all.find((x) => x.id === id);
    if (!g) throw new JoyError(`No goal ${id} (money_goals lists them; a goal put away is not there).`);
    return g;
  };

  tool(
    ctx,
    "money_goal_save",
    {
      scopes: WRITE,
      write: true,
      fallback: "Could not save that goal.",
      description:
        "Change a goal (goal_id from money_goals; what you leave out stays): name, target_rupees as typed ('1,00,000'), target_date '2028-03-30', priority (1 fills first), bucket needs (from savings, by priority) or wants (from your own spending money each month until its date; a want needs a date), safety_net for a need (only a named withdrawal draws it). add_anyway true only when joy said it is already here and the person says both are real. Ask the person first.",
      input: {
        goal_id: z.string().min(1).max(80),
        name: z.string().min(1).max(80).optional(),
        target_rupees: z.string().min(1).max(24).optional(),
        target_date: ymd.optional(),
        priority: z.number().int().min(0).max(1000).optional(),
        bucket: z.enum(["needs", "wants"]).optional(),
        safety_net: z.boolean().optional(),
        add_anyway: z.boolean().optional(),
      },
    },
    async (a: { goal_id: string; name?: string; target_rupees?: string; target_date?: string; priority?: number; bucket?: "needs" | "wants"; safety_net?: boolean; add_anyway?: boolean }) => {
      const g = await stored(a.goal_id);
      const bucket = a.bucket ?? g.bucket;
      const body: Record<string, unknown> = {
        goal_id: g.id,
        name: a.name ?? g.name,
        kind: g.kind,
        target_date: a.target_date ?? g.target_date,
        priority: a.priority ?? g.priority,
        account_id: g.account_id,
        bucket,
        repeat_months: g.repeat_months,
        hold: g.hold,
      };
      // As typed: the server turns the rupees into paise; else the stored paise.
      if (a.target_rupees !== undefined) body.target = a.target_rupees;
      else body.target_paise = g.target_paise;
      if (bucket === "needs") body.safety_net = a.safety_net ?? g.safety_net;
      else if (a.safety_net) throw new JoyError("Only a need can be part of the safety net.");
      await client.post("/api/goals/update", body, `mcp-goal:${crypto.randomUUID()}`, a.add_anyway);
      return `Saved ${String(body.name)}.`;
    },
  );

  tool(
    ctx,
    "money_goal_put_away",
    {
      scopes: WRITE,
      write: true,
      destructive: true,
      fallback: "Could not put that goal away.",
      description:
        "Put a goal away (goal_id from money_goals): the app's delete. It leaves the plan and its money stops being held for it; its history stays and the web app can bring it back. Ask the person first.",
      input: { goal_id: z.string().min(1).max(80) },
    },
    async ({ goal_id }: { goal_id: string }) => {
      const g = await stored(goal_id);
      await client.post("/api/goals/archive", { goal_id }, `mcp-goal-away:${crypto.randomUUID()}`);
      return `Put away ${g.name}.`;
    },
  );

  tool(
    ctx,
    "money_goal_skip",
    {
      scopes: WRITE,
      write: true,
      fallback: "Could not skip that goal.",
      description:
        "Skip a goal for a pay period (skip true) or put it back (false). month '2027-06' is that month's pay period, a later one skipped ahead; left out, this one. Skipping puts nothing in for that period and moves a dated goal a month later. Ask the person first.",
      input: { goal_id: z.string().min(1).max(80), skip: z.boolean(), month: ym.optional() },
    },
    async ({ goal_id, skip, month }: { goal_id: string; skip: boolean; month?: string }) => {
      const g = await stored(goal_id);
      await client.post("/api/goals/skip", { goal_id, skip, ...(month ? { month } : {}) }, `mcp-goal-skip:${crypto.randomUUID()}`);
      const when = month ?? "this pay period";
      return skip ? `${g.name} is skipped for ${when}.` : `${g.name} is back on for ${when}.`;
    },
  );
}
