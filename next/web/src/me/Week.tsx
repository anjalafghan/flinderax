import { PageTitle } from "@/components/ui/page-title";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { inr } from "@/money/format";
import type { DayView, WeekView } from "@/services/generated";
import { cn } from "@/utils/cn";
import { useFood, useTick, useWeek } from "./goodWeek";

const WEEKDAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
/** "2026-12-15" -> "Tuesday" (the calendar day as written, never the clock). */
const weekday = (d: string) => WEEKDAYS[new Date(`${d}T00:00:00Z`).getUTCDay()];

const HABITS = [
  ["gym", "Gym"],
  ["healthy", "Ate healthy"],
] as const;

/** One habit on one day: a toggle while the day can change, else a plain mark. */
function Tick({ d, habit, label }: { d: DayView; habit: "gym" | "healthy"; label: string }) {
  const tick = useTick();
  const done = d[habit] === true;
  const name = `${label} on ${weekday(d.day)}`;
  const mark = done ? "✓" : d[habit] === false ? "–" : "";
  if (!d.can_change) {
    return (
      <span aria-label={name} className="inline-flex h-9 w-9 items-center justify-center rounded-pill border border-separator text-label-sm text-muted-foreground">
        {mark}
      </span>
    );
  }
  return (
    <button
      type="button"
      aria-label={name}
      aria-pressed={done}
      disabled={tick.isPending}
      onClick={() => tick.submit({ day: d.day, habit, done: !done })}
      className={cn("inline-flex h-9 w-9 items-center justify-center rounded-pill border border-foreground text-label-sm transition-colors duration-180 ease-state", done ? "bg-foreground text-background" : "bg-card text-foreground")}
    >
      {mark}
    </button>
  );
}

function WeekRows({ title, w }: { title: string; w: WeekView }) {
  return (
    <Panel aria-label={title} className="flex flex-col gap-3">
      <SectionHead as="h3" title={title} note={`${w.met} of 3`} />
      <table className="w-full border-collapse text-body-sm">
        <thead>
          <tr>
            <th className="text-left font-normal text-muted-foreground" />
            {w.days.map((d) => (
              <th key={d.day} className="font-normal text-muted-foreground">
                {weekday(d.day).slice(0, 3)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {HABITS.map(([habit, label]) => (
            <tr key={habit}>
              <th className="text-left font-normal">{label}</th>
              {w.days.map((d) => (
                <td key={d.day} className="py-1 text-center">
                  <Tick d={d} habit={habit} label={label} />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      <p className="m-0 text-body-sm text-muted-foreground">
        {w.money_tracked ? `Spending (automatic): ${inr(w.spent_paise)} of ${inr(w.share_paise)}` : "Spending is not tracked yet."}
      </p>
    </Panel>
  );
}

/** This week: the gym and eating ticks, the spend against the week's share, last week, the run. */
export function Week() {
  const week = useWeek();
  const food = useFood();
  const w = week.data;
  if (!w) return null;
  return (
    <section aria-label="This week" className="flex flex-col gap-4">
      <PageTitle title="This week" sub={`${w.run} in a row · best ${w.best_run}`} />
      {w.food.map((f) => (
        <Panel key={f.day} as="div" className="flex items-center justify-between gap-3">
          <p className="m-0 text-body-md">{f.text}</p>
          <div className="flex gap-2">
            <button type="button" className={pillClass} disabled={food.isPending} onClick={() => food.submit({ day: f.day, healthy: true })}>
              Yes
            </button>
            <button type="button" className={pillClass} disabled={food.isPending} onClick={() => food.submit({ day: f.day, healthy: false })}>
              No
            </button>
          </div>
        </Panel>
      ))}
      {w.ended && <p className="m-0 text-body-md text-foreground">{w.ended}</p>}
      {w.cap && <p className="m-0 text-body-sm text-muted-foreground">{w.cap}</p>}
      <WeekRows title="This week" w={w.this} />
      <WeekRows title="Last week" w={w.last} />
    </section>
  );
}
