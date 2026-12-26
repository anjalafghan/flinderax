import { useState } from "react";
import { Link } from "react-router-dom";
import { Input } from "@/components/ui/input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { dayRange, inr, shortDate } from "@/money/format";
import type { HabitAction, HabitBoard, HabitHours, HabitSchedule, PersonalHabit } from "@/services/generated";
import { cn } from "@/utils/cn";
import { useWeek } from "./goodWeek";

type Actions = { board: HabitBoard; busy: boolean; send: (a: HabitAction, done?: () => void) => void };
const pill = cn(pillClass, "joy-tap md:min-h-11");
const selected = cn(pill, "bg-foreground text-background hover:bg-foreground/90");
// A pill holding someone's own words may take two or three lines.
const wordy = "max-w-full rounded-card py-2 [overflow-wrap:anywhere]";
const names = ["Sun","Mon","Tue","Wed","Thu","Fri","Sat"];
const mask = (n: number) => 1 << n;
const time = (n: number) => [Math.floor(n / 60), n % 60].map(k => String(k).padStart(2, "0")).join(":");
const minutes = (s: string) => Number(s.slice(0,2)) * 60 + Number(s.slice(3));

function Days({ label, value, set, allowed = 127 }: { label: string; value: number; set: (n: number) => void; allowed?: number }) {
  return <fieldset className="m-0 min-w-0 border-0 p-0">
    <legend className="mb-2">{label}</legend>
    <div className="grid grid-cols-7 gap-1">{[1,2,3,4,5,6,0].map(n => {
      const on = !!(value & mask(n));
      return <button key={n} type="button" disabled={!(allowed & mask(n))} aria-pressed={on}
        className={cn("joy-tap min-h-11 rounded-input border border-separator text-label-sm disabled:opacity-30", on && "bg-foreground text-background")}
        onClick={() => set(value ^ mask(n))}>{names[n]}</button>;
    })}</div>
  </fieldset>;
}

function Clock({ label, value, set }: { label: string; value: number; set: (n: number) => void }) {
  return <label className="grid min-w-0 gap-1">{label}
    <Input type="time" required value={time(value)} onChange={e => { if (e.target.value) set(minutes(e.target.value)); }} />
  </label>;
}

export function ScheduleFields({ value: s, set }: { value: HabitSchedule; set: (s: HabitSchedule) => void }) {
  // A blank box in a closed section would stop Save without a word: open it, and the browser says why.
  return <details onInvalidCapture={e => { e.currentTarget.open = true; }}>
    <summary className="min-h-11 cursor-pointer py-3 font-semibold">Preferred days & short version</summary>
    <div className="grid gap-3">
      <Days label="Preferred days · leave blank for any day" value={s.preferred} set={preferred => set({ ...s, preferred })} />
      {!!s.preferred && <div className="grid grid-cols-2 gap-2">
        <Clock label="Start" value={s.at_min} set={at_min => set({ ...s, at_min })} />
        <label className="grid gap-1">Minutes<Input type="number" required min={1} max={240} value={s.minutes || ""} onChange={e => set({ ...s, minutes: Number(e.target.value) })} /></label>
      </div>}
      <label className="grid gap-1">Short version
        <Input maxLength={80} placeholder="Read one page" value={s.minimum} onChange={e => set({ ...s, minimum: e.target.value })} />
      </label>
      <span className="text-muted-foreground">Short days are recorded separately from your full goal.</span>
    </div>
  </details>;
}

export function WorkHours({ board, busy, send }: Actions) {
  const [hours, set] = useState<HabitHours>(board.hours ?? { weekdays: 62, office: 0, start_min: 540, end_min: 1080, commute: 0 });
  const [saved, save] = useState(false);
  return <details className="border-t border-separator text-body-sm">
    <summary className="min-h-11 cursor-pointer py-3 font-semibold">Work & commute {board.hours && "· saved"}</summary>
    <form className="grid gap-3" onChange={() => save(false)} onSubmit={e => {
      e.preventDefault();
      send({ action: "hours", hours }, () => save(true));
    }}>
      <p className="m-0">Joy checks your preferred times against these hours. Clear all workdays to turn this off.</p>
      <Days label="Working days" value={hours.weekdays} set={weekdays => { save(false); set({ ...hours, weekdays, office: hours.office & weekdays }); }} />
      <Days label="Office days" value={hours.office} allowed={hours.weekdays} set={office => { save(false); set({ ...hours, office }); }} />
      <div className="grid grid-cols-2 gap-2">
        <Clock label="Start work" value={hours.start_min} set={start_min => set({ ...hours, start_min })} />
        <Clock label="Finish work" value={hours.end_min} set={end_min => set({ ...hours, end_min })} />
      </div>
      <label className="grid gap-1">Commute each way in minutes<Input type="number" min={0} max={300} required value={hours.commute} onChange={e => set({ ...hours, commute: Number(e.target.value) })} /></label>
      <button className={pill} disabled={busy}>{saved ? "Hours saved ✓" : "Save hours"}</button>
    </form>
  </details>;
}

export function DayOptions({ habit: h, board, busy, send }: Actions & { habit: PersonalHabit }) {
  const day = board.today;
  const choice = h.choices.find(c => c.day === day);
  const choose = (kind: string, destination: string | null = null) => send({ action: "choose", habit_id: h.habit_id, day, kind, destination });
  if (choice) return <div className="flex flex-wrap items-center gap-2 text-body-sm">
    <span>{choice.destination ? "Moved to " + shortDate(choice.destination) : choice.kind === "rest" ? "Resting today" : "Short version done"}</span>
    <button disabled={busy} className={pill} onClick={() => choose("clear")}>Undo</button>
  </div>;
  const short = h.schedule.minimum;
  const light = board.low_energy && short;
  return <div className="text-body-sm">
    {h.due && <p className="m-0">{time(h.schedule.at_min)} · {h.schedule.minutes} min{h.conflict && " · Overlaps " + h.conflict}</p>}
    {light && <p className="my-1">Keep it small today. {short}</p>}
    <details open={!!(h.conflict || light)}>
      <summary className="min-h-11 cursor-pointer py-3 text-muted-foreground">Adjust today</summary>
      <div className="flex flex-wrap gap-2">
        {short && <button className={cn(pill, wordy, "text-left")} disabled={busy} onClick={() => choose("small")}>Did the short version · {short}</button>}
        <button className={pill} disabled={busy} onClick={() => choose("rest")}>Rest today</button>
        {h.alternatives.map(d => <button key={d} className={pill} disabled={busy} onClick={() => choose("move", d)}>Move to {shortDate(d)}</button>)}
      </div>
      {h.due && !h.alternatives.length && <p className="mb-0 mt-2">No other free day at that time this week.</p>}
    </details>
  </div>;
}

export function TodayPlans({ board }: { board: HabitBoard }) {
  const plans = board.outings.filter(o => !o.confirmed && o.day === board.today);
  if (!plans.length) return null;
  return <div className="grid gap-1 text-body-sm">
    {plans.map(o => <Link key={o.id} viewTransition to="/joy/calendar"
      className="flex min-h-11 items-center gap-3 rounded-input bg-raised px-3">
      <span className="font-mono tabular-nums">{time(o.at_min)}</span>
      <span className="min-w-0 [overflow-wrap:anywhere]">Us · {o.title}</span>
    </Link>)}
  </div>;
}

export function OutingLinks({ board, busy, send }: Actions) {
  const goals = board.habits.filter(h => !h.paused && !h.from_dates);
  const outings = board.outings.filter(o => o.confirmed && o.day >= board.week[0]);
  if (!board.habits.some(h => h.from_dates && !h.paused)) return null;
  if (!goals.length) return <p className="m-0 text-body-sm">Add a personal habit to link it to an outing.</p>;
  if (!outings.length) return <p className="m-0 text-body-sm">After you confirm a date, you can link other habits here.</p>;
  return <div className="border-t border-separator pt-3 text-body-sm">
    <h3 className="m-0 text-label-md">What else did you do together?</h3>
    <p className="my-1 text-muted-foreground">Tap to count a habit privately. Tap again to unlink.</p>
    {outings.map(o => <div key={o.id} className="mt-3">
      <p className="mb-2 [overflow-wrap:anywhere]">{shortDate(o.day)} · {o.title}</p>
      <div className="flex flex-wrap gap-2">{goals.map(h => {
        const linked = o.linked.includes(h.habit_id);
        return <button key={h.habit_id} className={cn(linked ? selected : pill, wordy)}
          aria-pressed={linked} aria-busy={busy} onClick={() => send({ action: "link", day: o.day, history_id: o.id, habit_id: h.habit_id, linked: !linked })}>
          {linked && "✓ "}{h.name}</button>;
      })}</div>
    </div>)}
  </div>;
}

export function LastWeek({ board }: { board: HabitBoard }) {
  const { data } = useWeek();
  const last = data?.last;
  if (!last || data.this.start !== board.week[0]) return null;
  const outings = board.habits.some(h => h.from_dates && !h.paused)
    ? board.outings.filter(o => o.confirmed && o.day >= last.start && o.day <= last.end) : [];
  const goals = board.habits.filter(h => h.previous);
  const logged = last.days.some(d => d.gym !== null || d.healthy !== null) ||
    goals.some(h => h.previous?.days.length || h.choices.some(c => c.day < board.week[0] && c.kind !== "move"));
  return <Panel className="grid gap-3 text-body-sm [overflow-wrap:anywhere]">
    <SectionHead title="Last week" note={dayRange(last.start, last.end)} />
    {!logged && <p className="m-0">No habit check-ins recorded. You can start with one today.</p>}
    {goals.map(h => {
      const p = h.previous!;
      const extra = h.choices.filter(c => c.day < board.week[0] && c.kind !== "move");
      return <div key={h.habit_id}>
        <strong>{p.name}</strong> · {p.paused
          ? `${p.days.length} logged · Paused`
          : `${p.days.length} of ${p.target} ${p.target === 1 ? "day" : "days"}${p.days.length >= p.target ? " · Goal met" : ""}`}
        {extra.map(c => <div key={c.day}>{shortDate(c.day)} · {c.kind === "small" ? "Short version" : "Rest"}</div>)}
      </div>;
    })}
    <Link viewTransition to="/me/week" className="inline-flex min-h-11 items-center underline">Gym {last.gym_days} · Healthy eating {last.healthy_days}</Link>
    {outings.map(o => <Link key={o.id} viewTransition to="/joy/kept" className="flex min-h-11 items-center underline">{shortDate(o.day)} · {o.title}</Link>)}
    {last.money_tracked && <p className="m-0">Personal spending · {inr(last.spent_paise)} of {inr(last.share_paise)}</p>}
  </Panel>;
}
