import { CheckMark } from "@/motion/CheckMark";
import { useGain } from "@/motion/useGain";
import { Heart, Plus, Star } from "lucide-react";
import { useState } from "react";
import { Link, useLocation } from "react-router-dom";
import { useScrollToHashOnce } from "@/money/scrollToHash";

import { Input } from "@/components/ui/input";
import { PageTitle } from "@/components/ui/page-title";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { dayRange, shortDate } from "@/money/format";
import type { HabitAction, PersonalHabit } from "@/services/generated";
import { WeekTicks } from "@/today/WeekTicks";
import { useToday } from "@/today/api";
import { cn } from "@/utils/cn";
import { useHabitBoard, useHabitWrite } from "./habitApi";
import { DayOptions, LastWeek, OutingLinks, ScheduleFields, WorkHours, TodayPlans } from "./HabitPlan";
import { MonthlyPractice } from "./Practice";
import { MePage } from "./WeekCard";

const flexible = { preferred: 0, at_min: 1200, minutes: 30, minimum: "" };
const weekday = new Intl.DateTimeFormat("en", { weekday: "short", timeZone: "UTC" });
const button = cn(pillClass, "md:min-h-11");
const primary = cn(button, "bg-foreground text-background hover:bg-foreground/90");

function Progress({ habit: h }: { habit: PersonalHabit }) {
  const count = h.days.length;
  const met = count >= h.target;
  const beat = useGain(count);
  const Icon = h.from_dates ? Heart : Star;
  return <>
    <span className="flex items-center gap-1 text-body-sm text-muted-foreground" aria-live="polite">
      {(h.from_dates || met) && <span ref={beat} aria-hidden className="inline-flex">
        <Icon size={14} className={met ? "fill-current" : undefined} />
      </span>}
      {`${count} of ${h.target} ${h.target === 1 ? "day" : "days"}${met ? " · Goal met" : ""}`}
    </span>
    <span aria-hidden className="mt-2 block w-full max-w-48 rounded-full bg-raised">
      <span className="joy-meter bg-foreground" style={{ transform: `scaleX(${Math.min(count / h.target, 1)})` }} />
    </span>
  </>;
}

function Editor({ habit, linked, save, cancel, busy }: {
  habit?: PersonalHabit; linked: boolean; save: (a: HabitAction) => void; cancel: () => void; busy: boolean;
}) {
  const [name, setName] = useState(habit?.name ?? "");
  const [target, setTarget] = useState(habit?.target ?? 3);
  const [schedule, setSchedule] = useState(habit?.schedule ?? flexible);
  const [dates, setDates] = useState(habit?.from_dates ?? false);
  return (
    <form className="surface-enter flex flex-col gap-4 py-3 text-body-sm" onSubmit={(e) => {
      e.preventDefault();
      if (!name.trim() || busy) return;
      // Without preferred days the minutes box is hidden, so a blank in it must not stop the save.
      const minutes = schedule.preferred ? schedule.minutes : schedule.minutes || flexible.minutes;
      const plan = !dates && schedule !== flexible ? { schedule: { ...schedule, minutes } } : {};
      save(habit ? { action: "edit", habit_id: habit.habit_id, name, target, ...plan } : { action: "create", name, target, from_dates: dates, ...plan });
    }}>
      {!habit && !linked && <label className="flex min-h-11 items-center gap-2">
        <input type="checkbox" className="accent-foreground" checked={dates} onChange={(e) => {
          setDates(e.target.checked);
          if (!name.trim() || name === "Time together") {
            setName(e.target.checked ? "Time together" : "");
            setTarget(e.target.checked ? 1 : 3);
          }
        }} />
        Count confirmed dates from Us
      </label>}
      {dates && <p className="m-0 text-muted-foreground">Each day counts once after you or your partner confirm the date happened. Your goal stays private.</p>}
      <label className="grid gap-1">Habit name
        <Input value={name} required maxLength={60} placeholder="Read on the train" onChange={(e) => setName(e.target.value)} />
      </label>
      <fieldset className="m-0 min-w-0 border-0 p-0">
        <legend className="mb-2">Days per week</legend>
        <div className="grid grid-cols-7 gap-1">
          {[1,2,3,4,5,6,7].map(n => <button type="button" key={n} aria-pressed={target === n}
            className={cn("joy-tap min-h-11 rounded-input border border-separator", target === n && "bg-foreground text-background")}
            onClick={() => setTarget(n)}>{n}</button>)}
        </div>
      </fieldset>
      {!dates && <ScheduleFields value={schedule} set={setSchedule} />}
      <div className="flex flex-wrap gap-2">
        <button type="submit" className={primary} disabled={busy || !name.trim()}>Save habit</button>
        <button type="button" className={button} disabled={busy} onClick={cancel}>Cancel</button>
      </div>
    </form>
  );
}

export function Habits({ brief = false }: { brief?: boolean }) {
  const query = useHabitBoard();
  const write = useHabitWrite();
  const [editing, setEditing] = useState<string | null>(null);
  const data = query.data;
  const { hash } = useLocation();
  useScrollToHashOnce(!brief && hash === "#together" ? hash : "", [data]);
  if (!data) {
    if (brief) return null;
    return query.error ? <p role="alert">Couldn’t load habits. <button className={button} onClick={() => void query.refetch()}>Retry</button></p>
      : <p role="status">Loading habits…</p>;
  }
  const habits = data.habits.filter(h => !brief || !h.paused);
  if (brief && !habits.length) return null;
  const actions = { board: data, busy: write.isPending, send: write.submit };
  if (brief) {
    const rank = (h: PersonalHabit) => h.due ? (h.conflict ? 0 : 1)
      : h.days.includes(data.today) || h.choices.some(c => c.day === data.today) ? 3 : 2;
    habits.sort((a,b) => rank(a) - rank(b) || (a.due && b.due ? a.schedule.at_min - b.schedule.at_min : 0));
  }
  const editor = (habit?: PersonalHabit) => <Editor habit={habit} linked={habits.some(h => h.from_dates)}
    busy={write.isPending} cancel={() => { write.reset(); setEditing(null); }}
    save={a => write.submit(a, () => setEditing(null))} />;
  return (
    <div className="grid min-w-0 gap-4">
    <Panel className="flex min-w-0 flex-col gap-2">
      <SectionHead title={brief ? "My habits" : dayRange(data.week[0], data.week[6])} note={brief
        ? <Link className="inline-flex min-h-11 items-center underline" viewTransition to="/me">View habits</Link>
        : <button className={button} disabled={editing !== null || write.isPending} onClick={() => setEditing("new")}><Plus size={15} aria-hidden />Add habit</button>} />
      {!brief && hash === "#together" && !editing && !habits.some(h => h.from_dates && !h.paused) &&
        <p id="together" className="m-0 scroll-mt-24 text-body-sm">{habits.some(h => h.from_dates)
          ? "Edit your paused Dates habit and choose Resume habit to link activities."
          : "Choose Add habit, then Count confirmed dates from Us. This goal is private."}</p>}
      {!brief && hash !== "#together" && !habits.length && !editing && <p className="m-0 text-body-md">Start with one small habit, or count time together from Us.</p>}
      {brief && <TodayPlans board={data} />}
      {editing === "new" && editor()}
      {editing === null && habits.some(h => !h.paused && !h.from_dates) && <label className="flex min-h-11 items-center gap-2 text-body-sm">
        <input type="checkbox" className="accent-foreground" checked={data.low_energy}
          onChange={e => write.submit({ action: "energy", day: data.today, low: e.target.checked })} />
        Low energy today
      </label>}
      {write.error && <p role="alert" className="m-0 text-body-sm text-accent-red">{write.error.message}</p>}
      <div className="divide-y divide-separator">
        {habits.map(h => {
          const done = h.days.includes(data.today);
          const deferred = h.choices.some(c => c.day === data.today && c.kind !== "small");
          const linkedToday = done && !h.manual.includes(data.today);
          const toggle = (day: string) => write.submit({ action: "check", habit_id: h.habit_id, day, done: !h.days.includes(day) });
          return <div key={h.habit_id} className="flex flex-col gap-2 py-3">
            <div className="flex items-center justify-between gap-2">
              <div className="min-w-0 flex-1">
                <h3 className="m-0 text-body-md font-semibold [overflow-wrap:anywhere]">{h.name}</h3>
                {h.paused ? <span className="text-body-sm">Paused</span> : <Progress habit={h} />}
              </div>
              {brief && !h.from_dates && linkedToday && <Link viewTransition to="/me#together" className="inline-flex min-h-11 items-center text-body-sm underline">From Us ✓</Link>}
              {brief && !h.from_dates && !linkedToday && !deferred && <button aria-label={h.name + " today"} aria-pressed={done} aria-busy={write.isPending}
                className={cn("joy-tap min-w-24", done ? primary : button)} onClick={() => toggle(data.today)}>{done ? "Done ✓" : "Check in"}</button>}
              {!brief && editing === null && <button className={button} aria-label={"Edit " + h.name} disabled={write.isPending} onClick={() => setEditing(h.habit_id)}>Edit</button>}
            </div>
            {!h.paused && !h.from_dates && !done && editing === null && <DayOptions {...actions} habit={h} />}
            {h.from_dates && !brief && !h.paused && <p id="together" className="m-0 scroll-mt-24 text-body-sm text-muted-foreground">Updates when either of you confirms a date happened. One check per day.</p>}
            {h.from_dates && <Link viewTransition to="/joy/kept" className="inline-flex min-h-11 items-center self-start text-body-sm underline">View dates in Us</Link>}
            {!brief && !h.paused && <div className="grid grid-cols-7 gap-1">
              {data.week.map(day => {
                const checked = h.days.includes(day);
                const status = h.choices.find(c => c.day === day);
                const label = status?.kind === "rest" ? "Rest" : status?.kind === "small" ? "Short" : status?.kind === "move" ? "Later" : null;
                return <button key={day} disabled={h.from_dates || (checked && !h.manual.includes(day)) || day > data.today || editing !== null}
                  aria-label={h.name + " on " + shortDate(day) + (label ? ", " + label : "")} aria-pressed={checked} aria-current={day === data.today ? "date" : undefined}
                  onClick={() => toggle(day)}
                  className={cn("joy-tap flex min-h-14 flex-col items-center justify-center gap-1 rounded-input border border-transparent text-label-sm",
                    day > data.today && "opacity-40", day === data.today && "border-foreground", checked ? "bg-foreground text-background" : "bg-raised")}>
                  {weekday.format(new Date(day))}
                  <CheckMark done={checked}>{label ?? Number(day.slice(-2))}</CheckMark>
                </button>;
              })}
            </div>}
            {editing === h.habit_id && <>
              {editor(h)}
              <button className={cn(button, "self-start")} disabled={write.isPending} onClick={() => write.submit(
                { action: "pause", habit_id: h.habit_id, paused: !h.paused }, () => setEditing(null)
              )}>{h.paused ? "Resume habit" : "Pause habit"}</button>
            </>}
          </div>;
        })}
      </div>
      {!brief && editing === null && <>
        <OutingLinks {...actions} />
        <WorkHours {...actions} />
      </>}
      {!brief && <p className="m-0 text-body-sm text-muted-foreground">Only you see these goals. They don’t change your Treat jar.</p>}
    </Panel>
    {!brief && <LastWeek board={data} />}
    </div>
  );
}

export default function HabitsPage() {
  const { data } = useToday();
  return <MePage>
    <PageTitle title="Habits" sub="Tap a day to check in or undo." />
    <div className="mt-6 grid items-start gap-4 lg:grid-cols-[3fr_2fr]">
      <Habits />
      <div className="flex min-w-0 flex-col gap-4">
        {data && <WeekTicks week={data.week} treatJarPaise={data.treat_jar_paise} />}
        <MonthlyPractice brief />
      </div>
    </div>
  </MePage>;
}
