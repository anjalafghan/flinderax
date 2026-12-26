import { useQuery } from "@tanstack/react-query";
import { CheckMark } from "@/motion/CheckMark";
import { useGain } from "@/motion/useGain";
import { Gift } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";
import { Input } from "@/components/ui/input";
import { Eyebrow, Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { useWrite } from "@/money/api";
import { shortDate } from "@/money/format";
import api from "@/services/api";
import type { Practice, PracticeAction, PracticeMonth } from "@/services/generated";
import { cn } from "@/utils/cn";

const choices = [
  { id: "sleep", title: "Wind down", cue: "After brushing my teeth", full: "put my phone away 30 minutes before bed", small: "charge my phone out of reach", tip: "Give yourself room for 7+ hours of sleep. The check is for the routine, even on a restless night." },
  { id: "walk", title: "Get moving", cue: "After lunch", full: "walk briskly for 10 minutes", small: "take a two-minute walk", tip: "Save a favourite podcast for walks. Build up gradually toward 150 minutes of moderate activity a week, alongside strength work on two days." },
  { id: "focus", title: "Build a skill", cue: "On the train home or after closing work", full: "work on one coding problem for 20 minutes", small: "write one example or test case", tip: "Try from memory first. Leave the next step in a comment so tomorrow is easy to start." },
  { id: "connect", title: "Make time for someone", cue: "After dinner", full: "give someone ten minutes of undivided attention", small: "send a thoughtful message", tip: "Ask about something they mentioned last time. Their reply is up to them." },
  { id: "cook", title: "Make meals easier", cue: "While clearing up dinner", full: "prep fruit or vegetables for tomorrow", small: "set out a piece of fruit", tip: "Keep the easiest option where you’ll see it first." },
  { id: "phone", title: "Reclaim the morning", cue: "When I turn off my alarm", full: "leave feeds closed for the first 20 minutes", small: "get up before opening a feed", tip: "Move your most tempting app off the home screen. Keep calls and essential tools easy to reach." },
];
const focusOf = (id: string) => choices.find((c) => c.id === id) ?? choices[0];
const path = "/api/week/practice";
const key = ["practice"] as const;
const button = cn(pillClass, "md:min-h-11");
const primary = cn(button, "bg-foreground text-background hover:bg-foreground/90");
const defaultReward = "A favourite episode or a game, just for fun";
const monthLabel = (month: string) => new Date(month + "-01T00:00:00Z").toLocaleDateString("en", { month: "long", timeZone: "UTC" });

function Editor({ month, current, previous, save, close, busy }: {
  month: string; current?: PracticeMonth; previous?: PracticeMonth; save: (action: PracticeAction) => void; close: () => void; busy: boolean;
}) {
  const suggestion = choices[(Number(month.slice(-2)) - 1) % choices.length];
  const [focus, setFocus] = useState(current ? focusOf(current.focus) : suggestion);
  const [cue, setCue] = useState(current?.cue ?? focus.cue);
  const [reward, setReward] = useState(current?.reward ?? defaultReward);
  return (
    <form className="flex flex-col gap-3 text-body-sm" onSubmit={(e) => {
      e.preventDefault();
      save({ action: "plan", month, focus: focus.id, cue, reward });
    }}>
      {previous && !current && <div className="rounded-input bg-raised p-3">
        <p className="m-0">{monthLabel(previous.month)} · {previous.days} days of {focusOf(previous.focus).title.toLowerCase()}. Was the cue easy to remember?</p>
        <button type="button" className={cn(button, "mt-2")} onClick={() => {
          setFocus(focusOf(previous.focus)); setCue(previous.cue); setReward(previous.reward);
        }}>Repeat that plan</button>
      </div>}
      {current?.days ? <p className="m-0">Keep this month’s practice and adjust when you do it. You can pick another next month.</p> :
        <div className="flex flex-wrap gap-2" role="group" aria-label="Choose one practice">
          {choices.map((c) => <button type="button" key={c.id} aria-pressed={c === focus} className={c === focus ? primary : button}
            onClick={() => { setFocus(c); setCue(c.cue); }}>{c.title}</button>)}
        </div>}
      <label>When will you start?
        <Input required maxLength={100} value={cue} onChange={(e) => setCue(e.target.value)} />
      </label>
      <p className="m-0">I’ll {focus.full}. On a busy day I’ll {focus.small}.</p>
      <p className="m-0 text-muted-foreground">{focus.tip}</p>
      <label>My free treat every four days I practise
        <Input required maxLength={100} value={reward} onChange={(e) => setReward(e.target.value)} />
      </label>
      <div className="flex flex-wrap gap-2">
        <button type="submit" className={primary} disabled={busy || !cue.trim() || !reward.trim()}>{current ? "Save plan" : "Start this practice"}</button>
        <button type="button" className={button} onClick={close}>Cancel</button>
      </div>
    </form>
  );
}

function Stamps({ count }: { count: number }) {
  const beat = useGain(Math.floor(count / 4));
  const filled = count === 0 ? 0 : (count - 1) % 4 + 1;
  return <div className="flex items-center gap-2" aria-hidden>
    {[1, 2, 3, 4].map((n) => <span key={n} ref={n === 4 ? beat : undefined} className={cn("grid size-8 place-items-center rounded-full border border-dashed border-muted-foreground font-mono text-label-sm transition-colors", n <= filled && "border-solid border-foreground bg-foreground text-background")}>
      <CheckMark done={n <= filled}>{n === 4 ? <Gift size={16} /> : n}</CheckMark>
    </span>)}
  </div>;
}

function Reward({ m, send, busy }: { m: PracticeMonth; send: (a: PracticeAction) => void; busy: boolean }) {
  const record = (undo: boolean) => send({ action: "enjoy", month: m.month, expected: m.enjoyed, undo });
  return <div className="flex flex-col gap-2">
    {m.ready > 0 && <div className="flex flex-wrap items-center justify-between gap-2 rounded-input bg-raised p-3">
      <span className="text-body-sm"><strong>{m.ready} ready</strong> · {m.reward}</span>
      <button type="button" className={button} disabled={busy} onClick={() => record(false)}>I enjoyed it</button>
    </div>}
    {m.enjoyed > 0 && <div className="flex flex-wrap items-center justify-between gap-2 text-body-sm">
      <span>{m.enjoyed} enjoyed</span>
      <button type="button" className={button} disabled={busy} onClick={() => record(true)}>Undo last reward</button>
    </div>}
  </div>;
}

/** The brief version lives on Today. Treats holds the plan, corrections and the year in review. */
export function MonthlyPractice({ brief = false }: { brief?: boolean }) {
  const q = useQuery({ queryKey: key, queryFn: () => api.get<Practice>(path).then((r) => r.data) });
  const write = useWrite<PracticeAction, Practice>(path, [key]);
  const [editing, setEditing] = useState(false);
  const [chosen, choose] = useState("");
  const data = q.data;
  if (!data) return q.error && !brief ? <p role="alert">Couldn’t load your monthly practice. <button className={button} onClick={() => void q.refetch()}>Retry</button></p> : null;
  const { today, months, days } = data;
  const month = today.slice(0, 7);
  const year = month.slice(0, 4);
  const m = months.find((x) => x.month === month);
  const history = months.filter((x) => x.month !== month);
  const focus = m && focusOf(m.focus);
  const day = !brief && chosen.startsWith(month) && chosen <= today ? chosen : today;
  const checked = days.find((x) => x.day === day);
  const last = days.filter((d) => d.day < day).at(-1)?.day;
  const back = last && Number(day.slice(-2)) - Number(last.slice(-2)) > 1;
  const busy = write.isPending;
  const send = (a: PracticeAction) => write.submit(a, () => setEditing(false));
  const mark = (small: boolean | null) => m && send({ action: "check", day, focus: m.focus, small });
  const total = months.reduce((n, x) => x.month.startsWith(year) ? n + x.days : n, 0);
  if (brief && (!m || m.paused)) return <Link to="/me/treats" className={cn(button, "self-start")}>{m ? "Resume your practice" : "Choose one habit for " + monthLabel(month)}</Link>;
  return <Panel aria-label="Monthly practice" className="flex min-w-0 flex-col gap-3 [overflow-wrap:anywhere]">
    <div className="flex flex-wrap items-center justify-between gap-2">
      <Eyebrow dot={m?.days ? "emerald" : undefined}>{monthLabel(month)} practice</Eyebrow>
      {m && <Stamps count={m.days} />}
    </div>
    {editing ? <Editor month={month} current={m} previous={history[0]} save={send} busy={busy} close={() => setEditing(false)} /> :
      m && focus ? <>
        <SectionHead title={focus.title} note={m.days === 1 ? "1 day" : m.days + " days"} />
        {m.paused ? <p className="m-0 text-body-sm">Paused. Your progress stays here.</p> : <>
          <p className="m-0 text-body-md">{m.cue}, I’ll {focus.full}.</p>
          <p className="m-0 text-body-sm text-muted-foreground">Short version · {focus.small}.</p>
          {!brief && <label className="flex flex-wrap items-center gap-2 text-label-sm">Check-in day
            <Select className="w-auto" value={day} onChange={(e) => choose(e.target.value)}>
              {Array.from({ length: Number(today.slice(-2)) }, (_, i) => {
                const d = month + "-" + String(Number(today.slice(-2)) - i).padStart(2, "0");
                return <option key={d} value={d}>{d === today ? "Today" : shortDate(d)}{days.some((x) => x.day === d) ? " ✓" : ""}</option>;
              })}
            </Select>
          </label>}
          <div role="status" className="text-body-sm">
            {checked ? (back ? "Welcome back. " : "") + (checked.small ? "Short version done. Full credit." : "Done. That day counts.") :
              back ? "A gap is fine. One small step gets you back." : "Either version counts. Days can be apart."}
          </div>
          <div className="flex flex-wrap gap-2">
            {checked ? <button type="button" className={button} disabled={busy} onClick={() => mark(null)}>Undo check-in</button> : <>
              <button type="button" className={primary} disabled={busy} onClick={() => mark(false)}>I did it</button>
              <button type="button" className={button} disabled={busy} onClick={() => mark(true)}>Did the short version</button>
            </>}
          </div>
        </>}
        <div className="border-t border-separator pt-3 text-body-sm" aria-live="polite">
          {!m.ready && <p className="m-0">{4 - m.days % 4} more {m.days % 4 === 3 ? "day" : "days"} for your next free treat · {m.reward}</p>}
          <Reward m={m} send={send} busy={busy} />
        </div>
        {brief ? <Link to="/me/treats" className="inline-flex min-h-11 items-center text-label-sm underline">Open Treats</Link> :
          <div className="flex flex-wrap gap-2">
            <button type="button" className={button} onClick={() => setEditing(true)}>Edit plan</button>
            <button type="button" className={button} disabled={busy} onClick={() => send({ action: "pause", month, paused: !m.paused })}>{m.paused ? "Resume" : "Pause"}</button>
          </div>}
      </> : <>
        <SectionHead title="One small thing to repeat" />
        <p className="m-0 text-body-sm">Pick a cue and something you enjoy. Every four days you practise this month earns a free treat. Short versions count, even after a break.</p>
        <button type="button" className={cn(primary, "self-start")} onClick={() => setEditing(true)}>Choose a practice</button>
      </>}
    {!brief && months.length > 0 && <details>
      <summary className="min-h-11 cursor-pointer py-3 text-label-sm">{year} · {total} {total === 1 ? "day" : "days"} logged · History {history.some((h) => h.ready) && "· Rewards waiting"}</summary>
      <div className="flex flex-col gap-3">
        {months.map((h) => <div key={h.month} className="border-t border-separator pt-3 text-body-sm">
          <strong>{monthLabel(h.month)} {h.month.slice(0, 4)}</strong> · {focusOf(h.focus).title} · {h.days} days
          {h !== m && <Reward m={h} send={send} busy={busy} />}
        </div>)}
      </div>
    </details>}
    {write.error && <p role="alert" className="m-0 text-body-sm text-accent-red">{write.error.message}</p>}
  </Panel>;
}
