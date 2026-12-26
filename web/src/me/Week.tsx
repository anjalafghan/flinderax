import { Retry } from "@/components/ui/retry";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { PageTitle } from "@/components/ui/page-title";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { inr } from "@/money/format";
import { useState, type FormEvent } from "react";
import { Link } from "react-router-dom";

import { AskForm } from "@/components/ui/ask-form";
import { Input } from "@/components/ui/input";
import { MoneyInput } from "@/components/ui/money-input";
import type { DayView, WeekSettingsOut, WeekView } from "@/services/generated";
import { cn } from "@/utils/cn";
import { paiseToInput } from "@/utils/money";
import { CheckMark } from "@/motion/CheckMark";
import { HabitYear } from "./HabitYear";
import { useFood, useTargets, useTick, useWeek, useWeekSettings } from "./goodWeek";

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
      <span aria-label={name} className="inline-flex h-11 w-11 items-center justify-center rounded-pill border border-separator text-label-sm text-muted-foreground">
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
      className={cn("joy-tap inline-flex h-11 w-11 items-center justify-center rounded-pill border border-foreground text-label-sm transition-colors duration-180 ease-state", done ? "bg-foreground text-background" : "bg-card text-foreground")}
    >
      <CheckMark done={done}>{d[habit] === false ? "–" : ""}</CheckMark>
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
            <th className="text-left font-normal text-muted-foreground max-md:hidden" />
            {w.days.map((d) => (
              <th key={d.day} className="font-normal text-muted-foreground">
                {weekday(d.day).slice(0, 3)}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {HABITS.flatMap(([habit, label]) => [
            // On a phone the name sits on its own row, so seven 44px ticks fit across.
            <tr key={`${habit}-name`} className="md:hidden">
              <th colSpan={7} className="pt-2 text-left font-normal">
                {label}
              </th>
            </tr>,
            <tr key={habit}>
              <th className="text-left font-normal max-md:hidden">{label}</th>
              {w.days.map((d) => (
                <td key={d.day} className="py-1 text-center">
                  <Tick d={d} habit={habit} label={label} />
                </td>
              ))}
            </tr>,
          ])}
        </tbody>
      </table>
      <p className="m-0 text-body-sm text-muted-foreground">
        {w.money_tracked ? `Spending (automatic): ${inr(w.spent_paise)} of ${inr(w.share_paise)}` : "Spending is not tracked yet."}
      </p>
    </Panel>
  );
}

const days = (text: string) => text.replace(/\D/g, "").slice(0, 1);

/** The habits' targets (days a week) and the monthly eating-out limit; an empty limit is none. */
function TargetsForm({ now }: { now: WeekSettingsOut }) {
  const save = useTargets();
  const [gym, setGym] = useState(String(now.gym_days));
  const [healthy, setHealthy] = useState(String(now.healthy_days));
  const [cap, setCap] = useState(now.eating_out_cap_paise == null ? "" : paiseToInput(now.eating_out_cap_paise));
  const submit = (e: FormEvent) => {
    e.preventDefault();
    save.submit({ gym_days: Number(gym), healthy_days: Number(healthy), eating_out_cap: cap.trim() });
  };
  return (
    <Panel as="div" className="flex flex-col gap-3">
      <SectionHead as="h3" title="Targets" note="All three make a good week" />
      <p className="m-0 text-body-md text-foreground">
        Gym {now.gym_days} days · healthy {now.healthy_days} days · eating out {now.eating_out_cap_paise == null ? "no limit" : `up to ${inr(now.eating_out_cap_paise)} a month`}
      </p>
      <AskForm label="Change targets" plus={false}>
        {() => (
      <form aria-label="Weekly targets" onSubmit={submit} className="flex flex-wrap items-end gap-3">
        <label className="flex w-36 flex-col gap-1 text-label-sm text-muted-foreground">
          Gym days a week
          <Input inputMode="numeric" value={gym} onChange={(e) => setGym(days(e.target.value))} />
        </label>
        <label className="flex w-36 flex-col gap-1 text-label-sm text-muted-foreground">
          Healthy days a week
          <Input inputMode="numeric" value={healthy} onChange={(e) => setHealthy(days(e.target.value))} />
        </label>
        <label className="flex w-44 flex-col gap-1 text-label-sm text-muted-foreground">
          Eating out a month (₹)
          <MoneyInput value={cap} onChange={(e) => setCap(e.target.value)} placeholder="No limit" />
        </label>
        <button type="submit" className={pillClass} disabled={save.isPending || !gym || !healthy}>
          Save targets
        </button>
      </form>
        )}
      </AskForm>
      {save.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {save.error.message}
        </p>
      )}
    </Panel>
  );
}

/** This week: the gym and eating ticks, the spend against the week's share, last week, the run. */
export function Week() {
  const week = useWeek();
  const food = useFood();
  const settings = useWeekSettings();
  const w = week.data;
  if (!w) return week.isPending ? <CardsSkeleton label="Loading your week" /> : <Retry message="Couldn't load your week." onRetry={() => void week.refetch()} />;
  return (
    <section aria-label="This week" className="flex flex-col gap-4">
      <PageTitle title="Good weeks" sub={`${w.run} in a row · best ${w.best_run}`} />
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
      <Link to="/me/treats" className="flex min-h-11 items-center text-body-sm underline underline-offset-4">
        One, two or three targets earn 5%, 15% or 25% of the treat budget after a gym or healthy check-in. Open Treats
      </Link>
      <WeekRows title="Last week" w={w.last} />
      <HabitYear />
      {settings.data && <TargetsForm key={JSON.stringify(settings.data)} now={settings.data} />}
    </section>
  );
}
