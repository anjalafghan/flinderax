// Days marked by hand ("the day we met", a night that wasn't a slip): list them, and fill in their
// slips so they read like any slip from the jar. Filling in (dates_dress_custom) touches blanks only;
// changing what is there, the title included, is its own tool (dates_edit_custom), as is merging the jar
// slip a day turned out to be (dates_merge_slip).
import { z } from "zod";
import { JoyError } from "./client.ts";
import { shortHash } from "./inbox.ts";
import { DATES, prompt, tool, type Ctx } from "./register.ts";

export const DRESS_FIELDS = {
  notes: z.string().max(2000).optional(),
  venue: z.string().max(120).optional(),
  area: z.string().max(120).optional(),
  location: z
    .string()
    .regex(/^-?\d{1,2}(\.\d+)?,\s*-?\d{1,3}(\.\d+)?$/)
    .optional(),
  tags: z.string().max(400).optional(),
  energy: z.enum(["low", "med", "high"]).optional(),
  duration: z.enum(["short", "half_day", "full_day", "weekend"]).optional(),
  best_time: z.enum(["morning", "afternoon", "evening", "night"]).optional(),
  minutes: z.number().int().min(10).max(10080).optional(),
  hours: z.string().max(200).optional(),
  cover: z.enum(["indoor", "outdoor", "mixed"]).optional(),
  bring: z.string().max(200).optional(),
  station: z.string().max(60).optional(),
  station_walk_min: z.number().int().min(0).max(120).optional(),
  url: z.string().url().max(300).optional(),
  in_jar: z.boolean().optional(),
};
type DressArgs = { slip_id: number } & {
  [K in keyof typeof DRESS_FIELDS]?: z.infer<(typeof DRESS_FIELDS)[K]>;
};

const { in_jar: _, ...DETAILS } = DRESS_FIELDS;
export const EDIT_FIELDS = { title: z.string().min(1).max(120).optional(), ...DETAILS };
type EditArgs = { slip_id: number } & {
  [K in keyof typeof EDIT_FIELDS]?: z.infer<(typeof EDIT_FIELDS)[K]>;
};

export const DRESS_PROMPT = [
  "Go through the days we marked by hand in joy (dates that never were slips) and make each one as good as a slip from the jar.",
  "1. Call dates_custom. Work on the ones with dressed: false, oldest first. Leave the title alone: never suggest renaming it (dates_edit_custom can, only when I ask).",
  "2. For each, work out what it was from the title, the place and the day (look the place up if it is a real venue: what it is known for, the area, nearest station, hours, a link). Ask me what you can't know (what we did, how it felt) rather than inventing it.",
  "3. Show me, per day, the details you would add: notes (two or three warm, specific sentences in our voice, the way our other slips read: call dates_slips for examples), area, location, tags, energy, duration, best time, how long, indoor/outdoor, what to bring, station, link. And whether it should go in the jar to be drawn again: yes for a place or activity we'd repeat, no for a one-time milestone like the day we met.",
  "4. Only after my yes, call dates_dress_custom once per day. It fills blanks only; report what it filled and what it left alone.",
  "5. Any kept date can have a 3D keepsake of its own. When you are in the flinderax repository, offer the improve-the-kept skill (tools/keepsakes3d: ask me about the date first, then model it, check it and put it on the date). Outside the repository, list the days that still need one.",
  "Never touch slips that were drawn from the jar, and never reveal a sealed surprise or my partner's private answers.",
].join("\n");

export function registerCustomDates(ctx: Ctx) {
  tool(
    ctx,
    "dates_custom",
    {
      scopes: DATES,
      description:
        "Days we marked by hand rather than drew from the jar (the day we met, an evening that wasn't a slip), newest first: the one-off slip behind each (slip_id, title, kept_on days, place, kind) with whatever details it has, and dressed: false while it has no notes yet. Slips that were joined to the jar no longer show here. Amounts in paise. Read-only.",
    },
    () => ctx.client.get("/api/dates/custom"),
  );

  tool(
    ctx,
    "dates_dress_custom",
    {
      scopes: ["dates:write"],
      write: true,
      fallback: "Could not fill in that slip.",
      description:
        'Fill in the slip of one hand-marked day (slip_id from dates_custom) so it reads like a jar slip: notes, place, map location ("19.06, 72.83"), tags, energy, duration, best time, minutes, hours ("tue-sun 12:00-23:30"), indoor/outdoor, what to bring, nearest station and walk, a link. Only blank fields are filled (energy and duration may be set the first time, while the slip has no notes). in_jar: true also puts it in the jar to be drawn again (not for one-time milestones). Answers which fields were filled and which were left alone. To change what is already there or the title, use dates_edit_custom. Ask the person first.',
      input: { slip_id: z.number().int().positive(), ...DRESS_FIELDS },
    },
    async ({ slip_id, ...fields }: DressArgs) => {
      const body = Object.fromEntries(Object.entries(fields).filter(([, v]) => v !== undefined && v !== ""));
      const key = `mcp-dress:${slip_id}:${await shortHash(JSON.stringify(body))}`;
      return ctx.client.post(`/api/dates/slips/${slip_id}/dress`, body, key);
    },
  );

  tool(
    ctx,
    "dates_edit_custom",
    {
      scopes: ["dates:write"],
      write: true,
      fallback: "Could not change that slip.",
      description:
        "Change what one hand-marked day says (slip_id from dates_custom): its title, notes, place or any detail dates_dress_custom fills in. What you send is written over what is there; what you leave out stays. A title a jar slip already has is refused. Answers which fields changed. Ask the person first.",
      input: { slip_id: z.number().int().positive(), ...EDIT_FIELDS },
    },
    async ({ slip_id, ...fields }: EditArgs) => {
      const sent = Object.fromEntries(Object.entries(fields).filter(([, v]) => v !== undefined && v !== ""));
      if (!Object.keys(sent).length) throw new JoyError("Say what to change.");
      const body = { ...sent, replace: true };
      // Each edit is its own: changing a title back again must not be answered with the first answer.
      return ctx.client.post(`/api/dates/slips/${slip_id}/dress`, body, `mcp-edit:${crypto.randomUUID()}`);
    },
  );

  tool(
    ctx,
    "dates_merge_slip",
    {
      scopes: ["dates:write"],
      write: true,
      fallback: "Could not merge that slip.",
      description:
        "A hand-marked day turned out to be a slip already in the jar: merge that slip (from_slip_id, from dates_slips) into the day (slip_id, from dates_custom). The day keeps everything it says and takes the slip's details for its blanks; the slip is archived, not deleted, so it is not drawn again. Answers what was filled. Ask the person first.",
      input: { slip_id: z.number().int().positive(), from_slip_id: z.number().int().positive() },
    },
    ({ slip_id, from_slip_id }: { slip_id: number; from_slip_id: number }) =>
      ctx.client.post(`/api/dates/slips/${slip_id}/merge`, { from: from_slip_id }, `mcp-merge:${crypto.randomUUID()}`),
  );

  prompt(
    ctx,
    "dress_custom_dates",
    [...DATES, "dates:write"],
    {
      title: "Turn hand-marked days into proper slips",
      description:
        "Find the days we marked by hand and fill in their slips (and keepsakes) so they look as good as the jar's, with your yes first.",
    },
    () => DRESS_PROMPT,
  );
}
