import { useState } from "react";
import { Minus, Plus } from "lucide-react";
import { toast } from "@/components/ui/toast";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select } from "@/components/ui/select";
import { rate } from "@/services/checkin";
import { ResetButton } from "@/components/ui/reset-button";
import {
  useClearDietWeek,
  useDietWeek,
  useSaveDietWeek,
  type DietHabit,
  type DietOverview,
  type Week,
  type WeekInput,
} from "@/services/diet";
import { formatDay } from "@/utils/dates";
import { cn } from "@/utils/cn";
import { hue, ink, type Hue } from "@/components/feature/life/hue";
import { Meter } from "@/components/feature/glance/parts";
import { Milestone } from "@/components/feature/Milestone";

/** Each habit in turn gets a colour, so the bars are easy to tell apart. */
const HABIT_HUES: Hue[] = ["sun", "mint", "grape", "sky", "coral"];

/** How eating felt, from rough (coral) to great (grape). */
const FEEL_HUE: Record<number, Hue> = {
  1: "coral",
  2: "sun",
  3: "sky",
  4: "mint",
  5: "grape",
};

const SECTION =
  "relative flex flex-col gap-5 overflow-hidden glass rounded-2xl p-5 md:p-6";
const STEP_BTN =
  "inline-flex h-10 w-10 items-center justify-center rounded-full bg-card text-foreground transition-[transform,background-color] hover:bg-brand-tint active:scale-90 disabled:pointer-events-none disabled:opacity-40";

// 0 is "skip": the feel answer is optional and saves as null.
const FEEL: { value: number; label: string }[] = [
  { value: 1, label: "Rough" },
  { value: 2, label: "Meh" },
  { value: 3, label: "Okay" },
  { value: 4, label: "Good" },
  { value: 5, label: "Great" },
];

/** One habit as a cell: its name, a line filling toward the target, the count, and − / +. */
function Stepper({
  habit,
  value,
  color,
  onChange,
}: {
  habit: DietHabit;
  value: number;
  color: Hue;
  onChange: (next: number) => void;
}) {
  const pct = habit.target_days > 0 ? (value / habit.target_days) * 100 : 0;
  const hit = habit.target_days > 0 && value >= habit.target_days;
  return (
    <div className="flex items-center justify-between gap-3 rounded-xl bg-fill p-3.5">
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
        <span className="truncate text-[15px] font-medium">{habit.label}</span>
        <Meter
          value={pct}
          color={hit ? "hsl(var(--good))" : hue(color)}
          className="bg-card"
        />
        <span className="text-[13px] tabular-nums text-muted-foreground">
          {`${value} of ${habit.target_days} days`}
        </span>
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        <button
          type="button"
          aria-label={`Fewer days for ${habit.label}`}
          className={STEP_BTN}
          disabled={value <= 0}
          onClick={() => onChange(value - 1)}
        >
          <Minus className="h-4 w-4" aria-hidden />
        </button>
        <button
          type="button"
          aria-label={`More days for ${habit.label}`}
          className={STEP_BTN}
          disabled={value >= 7}
          onClick={() => onChange(value + 1)}
        >
          <Plus className="h-4 w-4" aria-hidden />
        </button>
      </div>
    </div>
  );
}

interface FormProps {
  habits: DietHabit[];
  week: Week;
  saving: boolean;
  onSave: (input: WeekInput) => void;
}

/**
 * The editable week. It is keyed by its week start in the parent, so switching weeks starts a fresh draft.
 * Local state holds only what the user has changed; everything else comes from the week the server sent.
 */
function WeekForm({ habits, week, saving, onSave }: FormProps) {
  const [days, setDays] = useState<Record<string, number>>({});
  const [feel, setFeel] = useState<number | null | undefined>(undefined);
  const [prep, setPrep] = useState<string | undefined>(undefined);
  const prepText =
    prep ??
    (week.prep_hours_x10 == null ? "" : String(week.prep_hours_x10 / 10));
  const prepHours = prepText.trim() === "" ? null : Number(prepText);
  const prepBad =
    prepHours !== null &&
    !(Number.isFinite(prepHours) && prepHours >= 0 && prepHours <= 168);

  const valueOf = (habit: DietHabit) =>
    days[habit.id] ??
    week.entries.find((e) => e.habit_id === habit.id)?.days_hit ??
    0;
  const feelValue = feel === undefined ? week.feel : feel;
  // A saved week with every food goal met is a milestone (Today's strip uses the same key).
  const allHit =
    habits.length > 0 &&
    habits.every(
      (h) =>
        h.target_days > 0 &&
        (week.entries.find((e) => e.habit_id === h.id)?.days_hit ?? 0) >=
          h.target_days,
    );

  const submit = () => {
    onSave({
      feel: feelValue ?? null,
      note: week.note,
      prep_hours_x10: prepHours === null ? null : Math.round(prepHours * 10),
      entries: habits.map((h) => ({ habit_id: h.id, days_hit: valueOf(h) })),
    });
  };

  return (
    <div className="flex flex-col gap-5">
      <Milestone id={`diet:${week.week_start}`} reached={allHit} />
      <div className="grid gap-3 sm:grid-cols-2">
        {habits.map((h, i) => (
          <Stepper
            key={h.id}
            habit={h}
            color={HABIT_HUES[i % HABIT_HUES.length]}
            value={valueOf(h)}
            onChange={(next) => setDays((d) => ({ ...d, [h.id]: next }))}
          />
        ))}
      </div>

      <div className="flex flex-col gap-4 border-t border-separator pt-4 lg:flex-row lg:items-end lg:justify-between">
        <fieldset className="m-0 flex min-w-0 flex-col border-0 p-0">
          <legend className="mb-2 text-[13px] font-semibold">
            How did eating feel?
          </legend>
          <div className="flex flex-wrap gap-1.5">
            {[{ value: 0, label: "Skip" }, ...FEEL].map((f) => {
              const selected = (feelValue ?? 0) === f.value;
              const fh = FEEL_HUE[f.value];
              return (
                <label
                  key={f.value}
                  className={cn(
                    "inline-flex min-h-9 cursor-pointer items-center rounded-full px-3.5 text-[14px] transition-colors has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring",
                    selected
                      ? "font-semibold"
                      : "bg-fill text-muted-foreground hover:text-foreground",
                  )}
                  style={
                    selected
                      ? fh
                        ? { background: hue(fh, 0.2), color: ink(fh) }
                        : {
                            background: "hsl(var(--brand-tint))",
                            color: "hsl(var(--brand-ink))",
                          }
                      : undefined
                  }
                >
                  <input
                    type="radio"
                    name="feel"
                    value={f.value}
                    checked={selected}
                    onChange={() => setFeel(f.value === 0 ? null : f.value)}
                    className="sr-only"
                  />
                  {f.label}
                </label>
              );
            })}
          </div>
        </fieldset>

        <div className="flex items-end gap-3">
          <div className="flex flex-col gap-1">
            <label
              htmlFor="week-prep-hours"
              className="text-[13px] font-semibold"
            >
              Learning / job search (hrs)
            </label>
            <Input
              id="week-prep-hours"
              inputMode="decimal"
              placeholder="0"
              value={prepText}
              onChange={(e) => setPrep(e.target.value)}
              aria-invalid={prepBad}
              aria-describedby={prepBad ? "week-prep-error" : undefined}
              className="w-28"
            />
          </div>
          <Button onClick={submit} disabled={saving || prepBad}>
            {saving ? "Saving..." : "Save week"}
          </Button>
        </div>
      </div>
      {prepBad && (
        <p
          id="week-prep-error"
          role="alert"
          className="m-0 text-[13px] text-destructive"
        >
          Enter hours as a number, like 3 or 4.5. Leave it blank if you are
          not looking.
        </p>
      )}
    </div>
  );
}

/** The last twelve weeks as a strip of small cells, oldest first: each shows its hit rate, or a dash. */
function RecentWeeks({
  recent,
  selected,
  canPick,
  onPick,
}: {
  recent: DietOverview["recent"];
  selected: string;
  canPick: (weekStart: string) => boolean;
  onPick: (weekStart: string) => void;
}) {
  // The server lists newest first; a strip reads left to right through time.
  const weeks = [...recent].reverse();
  return (
    <ol
      aria-label="Last 12 weeks"
      className="m-0 grid list-none grid-cols-6 gap-1.5 p-0 sm:grid-cols-12"
    >
      {weeks.map((w) => {
        const on = w.week_start === selected;
        const label = `Week of ${formatDay(w.week_start)}: ${w.logged ? rate(w.hit_bps) : "no entry"}`;
        const cell = cn(
          "flex w-full flex-col items-center gap-0.5 rounded-lg px-1 py-2 text-[12px] tabular-nums transition-colors",
          w.logged
            ? "bg-brand-tint text-brand-ink"
            : "bg-fill text-muted-foreground",
          on && "ring-2 ring-tint",
        );
        const body = (
          <>
            <span className="whitespace-nowrap">{formatDay(w.week_start)}</span>
            <span className={w.logged ? "font-semibold" : undefined}>
              {w.logged ? rate(w.hit_bps) : "—"}
            </span>
          </>
        );
        return (
          <li key={w.week_start}>
            {canPick(w.week_start) ? (
              <button
                type="button"
                onClick={() => onPick(w.week_start)}
                aria-pressed={on}
                aria-label={label}
                className={cn(cell, "hover:brightness-95")}
              >
                {body}
              </button>
            ) : (
              <span aria-label={label} className={cell}>
                {body}
              </span>
            )}
          </li>
        );
      })}
    </ol>
  );
}

/** This week's habit days and feel, a picker for a past week, and the last twelve weeks. */
export function WeekCard({ overview }: { overview: DietOverview }) {
  const save = useSaveDietWeek();
  const clearWeek = useClearDietWeek();
  const current = overview.week.week_start;
  const [weekStart, setWeekStart] = useState(current);
  const active = overview.habits.filter((h) => h.active);
  // The last eight weeks before this one: the server's recent list starts with the current week.
  const pastWeeks = overview.recent.slice(1, 9);
  const pickable = new Set([current, ...pastWeeks.map((w) => w.week_start)]);
  const isPast = weekStart !== current;
  const selectedWeekLogged =
    overview.recent.find((w) => w.week_start === weekStart)?.logged ?? false;
  // A past week loads what was logged then, so filling it in starts from that.
  const past = useDietWeek(weekStart, isPast);
  const week: Week = isPast
    ? (past.data ?? {
        week_start: weekStart,
        feel: null,
        note: "",
        entries: [],
      })
    : overview.week;

  const onSave = (input: WeekInput) =>
    save.mutate(
      { weekStart, week: input },
      {
        onSuccess: () => toast.success("Week saved."),
        onError: (e) =>
          toast.error(e.message || "Couldn't save the week. Try again."),
      },
    );

  return (
    <section aria-labelledby="health-week-title" className={SECTION}>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-1">
          <div className="flex flex-wrap items-center gap-2.5">
            <h2 id="health-week-title" className="m-0 title-2">
              {isPast ? `Week of ${formatDay(weekStart)}` : "This week"}
            </h2>
            <span
              className={cn(
                "rounded-full px-2.5 py-0.5 text-[12px] font-semibold",
                selectedWeekLogged ? "tone-good" : "tone-quiet",
              )}
            >
              {selectedWeekLogged ? "Saved" : "No entry yet"}
            </span>
          </div>
          <p className="m-0 text-sm text-muted-foreground">
            Add a rough count when it suits you. Edit anytime; an empty week
            simply means no entry.
          </p>
        </div>
        <div>
          <label htmlFor="health-week-pick" className="sr-only">
            Log a past week
          </label>
          <Select
            id="health-week-pick"
            value={weekStart}
            onChange={(e) => setWeekStart(e.target.value)}
            className="h-9 w-auto pr-8 text-[14px]"
          >
            <option value={current}>{`This week (${formatDay(current)})`}</option>
            {pastWeeks.map((w) => (
              <option key={w.week_start} value={w.week_start}>
                {`Week of ${formatDay(w.week_start)}`}
              </option>
            ))}
          </Select>
        </div>
      </div>

      {active.length > 0 ? (
        <>
          {isPast && past.isLoading && (
            <p className="m-0 text-sm text-muted-foreground" role="status">
              Loading this week…
            </p>
          )}
          <WeekForm
            key={`${weekStart}:${past.dataUpdatedAt}`}
            habits={active}
            week={week}
            saving={save.isPending}
            onSave={onSave}
          />
        </>
      ) : (
        <p className="empty-note m-0">
          Pick up to five habits to track each week.
        </p>
      )}

      <div className="flex flex-col gap-2 border-t border-separator pt-4">
        <div className="flex items-center justify-between gap-3">
          <h3 className="m-0 text-[13px] font-semibold">Last 12 weeks</h3>
          {active.length > 0 && (
            <ResetButton
              label={isPast ? "Clear this week" : "Clear this week's log"}
              disabled={clearWeek.isPending}
              confirm="Clear everything logged for this week (habit days, how it felt, the note)? It will no longer count as logged."
              onReset={() =>
                clearWeek.mutate(weekStart, {
                  onSuccess: () => toast.success("Week cleared."),
                  onError: (e) =>
                    toast.error(
                      e.message || "Couldn't clear the week. Try again.",
                    ),
                })
              }
            />
          )}
        </div>
        <RecentWeeks
          recent={overview.recent}
          selected={weekStart}
          canPick={(w) => pickable.has(w)}
          onPick={setWeekStart}
        />
      </div>
    </section>
  );
}
