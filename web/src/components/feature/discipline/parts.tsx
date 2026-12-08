// The pieces of the Rewards & Disciplines page (the 8 Dec mockup): discipline cards with a one-tap
// check-in, the pre-committed milestones, the star menu, the fund, and the two dialogs.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useNavigate } from "react-router-dom";
import {
  BookOpen,
  Check,
  CheckCheck,
  Dumbbell,
  Footprints,
  Gift,
  HeartHandshake,
  Moon,
  NotebookPen,
  RefreshCw,
  ShoppingBag,
  Star,
  Target,
  Ticket,
  UtensilsCrossed,
  X,
  type LucideIcon,
} from "lucide-react";

import { Button } from "@/components/ui/button";
import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Select } from "@/components/ui/select";
import { Stepper } from "@/components/ui/stepper";
import { Bar, Chip, Eyebrow, Panel, SectionHead } from "@/components/ui/panel";
import { segItemClass } from "@/components/ui/segmented";
import { toast } from "@/components/ui/toast";
import {
  useAddDiscipline,
  useAddDisciplineReward,
  useAddPerk,
  useCheckDay,
  useClaimDisciplineReward,
  useRemoveDiscipline,
  useRemoveDisciplineReward,
  useRemovePerk,
  useRewardDone,
  useSetDisciplineFund,
  useSkipWeek,
  useSpendPerk,
  useUnclaimDisciplineReward,
  type Discipline,
  type DisciplineFund,
  type DisciplineKind,
  type DisciplineOverview,
  type DisciplineReward,
  type DisciplineRewardKind,
  type DisciplineWeek,
} from "@/services/discipline";
import { formatINR, paiseToInput, toPaise } from "@/utils/money";
import { formatDay } from "@/utils/dates";
import { cn } from "@/utils/cn";
import { iconFor, plural, weekday, weekdayLong, type IconKey } from "@/components/feature/discipline/util";

const DISCIPLINE_ICONS: Record<IconKey, LucideIcon> = {
  gym: Dumbbell,
  read: BookOpen,
  sleep: Moon,
  food: UtensilsCrossed,
  shop: ShoppingBag,
  walk: Footprints,
  other: Target,
};

const TILE = "flex h-10 w-10 shrink-0 items-center justify-center rounded-input border border-separator bg-raised";
const IDEA = "rounded-pill border border-separator bg-raised px-3 py-1 text-label-sm text-foreground transition-colors duration-180 ease-state hover:border-foreground";

// -------------------------------------------------------------------------------------------------
// A dialog: the native <dialog>, so focus is trapped and Escape closes it.

export function Dialog({ open, onClose, title, children }: { open: boolean; onClose: () => void; title: string; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) {
      if (typeof d.showModal === "function") d.showModal();
      else d.setAttribute("open", "");
    } else if (!open && d.open) {
      if (typeof d.close === "function") d.close();
      else d.removeAttribute("open");
    }
  }, [open]);
  return (
    <dialog
      ref={ref}
      aria-label={title}
      onClose={onClose}
      onCancel={onClose}
      className="m-auto w-[min(28rem,calc(100vw-2rem))] rounded-card border border-separator bg-card p-0 text-foreground backdrop:bg-background/80"
    >
      {open && (
        <div className="flex flex-col gap-5 p-6">
          <div className="flex items-center justify-between gap-3">
            <h2 className="m-0 text-section-title">{title}</h2>
            <Button variant="ghost" size="sm" aria-label="Close" onClick={onClose}>
              <X className="h-4 w-4" aria-hidden />
            </Button>
          </div>
          {children}
        </div>
      )}
    </dialog>
  );
}

// -------------------------------------------------------------------------------------------------
// A discipline card

function DayRow({ d, week, today, label }: { d: Discipline; week: DisciplineWeek; today: string; label: string }) {
  const check = useCheckDay();
  return (
    <div className="flex items-center gap-1.5" role="group" aria-label={`${d.name}, ${label}`}>
      {week.days.map((day) => (
        <button
          key={day.day}
          type="button"
          aria-pressed={day.done}
          aria-label={`${weekdayLong(day.day)}: ${day.done ? "done" : "not done"}`}
          disabled={!day.can_change || check.isPending}
          onClick={() => check.mutate({ discipline_id: d.discipline_id, day: day.day, done: !day.done })}
          className={cn(
            "grid h-9 w-9 place-items-center rounded-pill border text-label-sm transition-colors duration-180 ease-state max-md:h-10 max-md:w-10",
            day.done ? "border-foreground bg-foreground text-background" : "border-separator bg-raised text-muted-foreground hover:border-foreground",
            day.day === today && !day.done && "border-foreground text-foreground",
            !day.can_change && "opacity-40",
          )}
        >
          {weekday(day.day)}
        </button>
      ))}
    </div>
  );
}

/** The nearest reward still to earn from this discipline. */
function milestoneFor(d: Discipline, rewards: DisciplineReward[]): DisciplineReward | undefined {
  return rewards
    .filter((r) => r.discipline_id === d.discipline_id && r.state !== "claimed")
    .sort((a, b) => a.weeks_target - a.progress - (b.weeks_target - b.progress))[0];
}

function StatusPill({ d }: { d: Discipline }) {
  const w = d.this_week;
  const unit = d.per_week === 7 || d.kind === "abstain" ? "d" : "";
  if (w.skipped) return <Chip className="border-accent-amber text-accent-amber">Let off</Chip>;
  return (
    <Chip shade={w.kept ? 1 : "raised"} className="whitespace-nowrap">
      {`${Math.min(w.done, d.per_week)} / ${d.per_week}${unit}`}
      {w.kept && " · Kept"}
    </Chip>
  );
}

export function DisciplineCard({ d, o }: { d: Discipline; o: DisciplineOverview }) {
  const check = useCheckDay();
  const skip = useSkipWeek();
  const remove = useRemoveDiscipline();
  const [noteOpen, setNoteOpen] = useState(false);
  const [note, setNote] = useState(d.today_note);
  const [fixOpen, setFixOpen] = useState(false);
  const icon: IconKey = iconFor(d);
  const Icon = DISCIPLINE_ICONS[icon];
  const w = d.this_week;
  const auto = d.kind === "abstain";
  const milestone = milestoneFor(d, o.rewards);
  const done = Math.min(w.done, d.per_week);
  const tag = auto ? "Auto · bank texts" : d.per_week === 7 ? "Daily" : "Trust";

  return (
    <Panel as="article" className="flex h-full flex-col justify-between gap-4 p-5">
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 items-start gap-3">
          <span className={TILE} aria-hidden>
            <Icon className={cn("h-5 w-5", w.kept ? "text-accent-emerald" : auto ? "text-accent-blue" : "text-foreground")} />
          </span>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="m-0 text-card-title text-foreground">{d.name}</h3>
              <Chip className={cn("py-0.5", auto && "text-accent-blue")}>
                {auto && <span aria-hidden className="h-1.5 w-1.5 rounded-pill bg-accent-blue" />}
                {tag}
              </Chip>
            </div>
            <p className="m-0 mt-0.5 text-body-sm text-muted-foreground">
              {milestone ? (
                <>
                  Milestone:{" "}
                  <span className={milestone.state === "earned" ? "text-accent-emerald" : "text-foreground"}>
                    {milestone.progress} of {plural(milestone.weeks_target, "wk")}
                  </span>{" "}
                  → {milestone.name}
                </>
              ) : d.per_week === 7 ? (
                "Every day"
              ) : (
                `${d.per_week} days a week`
              )}
            </p>
          </div>
        </div>
        <StatusPill d={d} />
      </div>

      <div className="flex flex-col gap-2">
        <div className="flex items-center justify-between gap-2 text-body-sm">
          <span className={w.kept ? "text-accent-emerald" : "text-muted-foreground"}>
            {w.kept ? "Week kept" : auto ? `No ${d.watch_words || d.watch_category} debits` : "This week"}
          </span>
          <span className="font-mono tabular-nums text-muted-foreground">
            Best run: {plural(d.best_run, "wk")} · {d.skips_left} let-off left
          </span>
        </div>
        <div className="grid gap-1.5" style={{ gridTemplateColumns: `repeat(${d.per_week}, minmax(0, 1fr))` }} aria-hidden>
          {Array.from({ length: d.per_week }, (_, i) => (
            <span
              key={i}
              className={cn(
                "h-2.5 rounded-pill",
                w.skipped || i < done ? (w.kept ? "bg-accent-emerald" : "bg-accent-blue") : "border border-separator bg-raised",
              )}
            />
          ))}
        </div>
      </div>

      {noteOpen && !auto && (
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            check.mutate({ discipline_id: d.discipline_id, day: o.today, done: true, note }, { onSuccess: () => setNoteOpen(false) });
          }}
        >
          <Input
            aria-label={`A note for ${d.name} today`}
            value={note}
            maxLength={140}
            placeholder="Optional note (upper body + 20 min incline)"
            onChange={(e) => setNote(e.target.value)}
          />
          <Button type="submit" size="sm" disabled={check.isPending}>
            Save
          </Button>
        </form>
      )}
      {!noteOpen && d.today_note && <p className="m-0 text-body-sm text-muted-foreground">“{d.today_note}”</p>}

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-separator pt-3">
        <div className="flex flex-wrap items-center gap-2">
          {auto ? (
            <Chip className={d.today_clean ? "text-accent-emerald" : "text-accent-red"}>
              <RefreshCw className="h-3.5 w-3.5" aria-hidden />
              {d.today_clean ? "Clean today so far · Auto" : "Slipped today"}
            </Chip>
          ) : d.done_today ? (
            <ConfirmButton size="sm" confirmLabel="Tap again to untick" onConfirm={() => check.mutate({ discipline_id: d.discipline_id, day: o.today, done: false })}>
              <CheckCheck className="h-4 w-4 text-accent-emerald" aria-hidden />
              Done today
            </ConfirmButton>
          ) : (
            <Button size="sm" variant="solid" disabled={check.isPending} onClick={() => check.mutate({ discipline_id: d.discipline_id, day: o.today, done: true })}>
              <Check className="h-4 w-4" aria-hidden />
              Check in today
            </Button>
          )}
          {!auto && (
            <Button size="sm" variant="secondary" aria-expanded={noteOpen} onClick={() => setNoteOpen((v) => !v)}>
              <NotebookPen className="h-4 w-4" aria-hidden />
              Note
            </Button>
          )}
        </div>
        {w.skipped ? (
          <Button size="sm" variant="ghost" onClick={() => skip.mutate({ discipline_id: d.discipline_id, week_start: w.start, skip: false })}>
            Take the let-off back
          </Button>
        ) : (
          w.can_skip && (
            <ConfirmButton
              size="sm"
              variant="ghost"
              confirmLabel="Tap again: one a month"
              onConfirm={() => skip.mutate({ discipline_id: d.discipline_id, week_start: w.start, skip: true })}
            >
              Use let-off (1/mo)
            </ConfirmButton>
          )
        )}
      </div>

      <div className="flex flex-col gap-3">
        <button
          type="button"
          className="self-start text-label-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
          aria-expanded={fixOpen}
          onClick={() => setFixOpen((v) => !v)}
        >
          {fixOpen ? "Hide the days" : auto ? "See the days" : "Fix a day"}
        </button>
        {fixOpen && (
          <div className="flex flex-col gap-3">
            <Eyebrow>This week</Eyebrow>
            <DayRow d={d} week={w} today={o.today} label="this week" />
            {d.last_week && (
              <>
                <Eyebrow>Last week · {d.last_week.kept ? "kept" : `${d.last_week.done} of ${d.per_week}`}</Eyebrow>
                <DayRow d={d} week={d.last_week} today={o.today} label="last week" />
                {d.last_week.can_skip && (
                  <ConfirmButton
                    size="sm"
                    className="self-start"
                    confirmLabel="Tap again: one a month"
                    onConfirm={() => skip.mutate({ discipline_id: d.discipline_id, week_start: d.last_week!.start, skip: true })}
                  >
                    Let last week off
                  </ConfirmButton>
                )}
              </>
            )}
            {auto && (
              <p className="m-0 text-body-sm text-muted-foreground">
                A day counts once it's over with no {d.watch_words || d.watch_category} debit in your bank texts.
              </p>
            )}
            <ConfirmButton
              size="sm"
              variant="destructive"
              className="self-start"
              confirmLabel="Tap again to stop it"
              onConfirm={() => remove.mutate(d.discipline_id)}
            >
              Stop this discipline
            </ConfirmButton>
          </div>
        )}
      </div>
    </Panel>
  );
}

// -------------------------------------------------------------------------------------------------
// New discipline

const DISCIPLINE_IDEAS: { name: string; per_week: number; kind: DisciplineKind; words?: string; category?: string }[] = [
  { name: "Gym", per_week: 4, kind: "days" },
  { name: "Read 20 minutes", per_week: 7, kind: "days" },
  { name: "In bed by 11:30", per_week: 5, kind: "days" },
  { name: "Cook at home", per_week: 5, kind: "days" },
  { name: "No food delivery", per_week: 7, kind: "abstain", words: "swiggy, zomato" },
  { name: "No impulse buys", per_week: 7, kind: "abstain", category: "shopping" },
];

export function NewDisciplineDialog({ open, onClose, o }: { open: boolean; onClose: () => void; o: DisciplineOverview }) {
  const add = useAddDiscipline();
  const [kind, setKind] = useState<DisciplineKind>("days");
  const [name, setName] = useState("");
  const [perWeek, setPerWeek] = useState(4);
  const [words, setWords] = useState("");
  const [category, setCategory] = useState("");
  const full = o.disciplines.length >= o.max_active;
  const taken = new Set(o.disciplines.map((d) => d.name.toLowerCase()));
  const watchless = kind === "abstain" && !words.trim() && !category;
  const submit = () => {
    if (!name.trim() || watchless) return;
    add.mutate(
      { name: name.trim(), per_week: perWeek, kind, watch_words: words, watch_category: category || null },
      {
        onSuccess: () => {
          setName("");
          setWords("");
          setCategory("");
          onClose();
        },
      },
    );
  };
  return (
    <Dialog open={open} onClose={onClose} title="New discipline">
      {full ? (
        <p className="m-0 text-body-md text-muted-foreground">{o.max_active} at once is plenty. Stop one to add another.</p>
      ) : (
        <form
          className="flex flex-col gap-4"
          onSubmit={(e) => {
            e.preventDefault();
            submit();
          }}
        >
          <div className="flex flex-wrap gap-1.5">
            {DISCIPLINE_IDEAS.filter((i) => !taken.has(i.name.toLowerCase())).map((i) => (
              <button
                key={i.name}
                type="button"
                className={IDEA}
                onClick={() => {
                  setName(i.name);
                  setPerWeek(i.per_week);
                  setKind(i.kind);
                  setWords(i.words ?? "");
                  setCategory(i.category ?? "");
                }}
              >
                {i.name}
              </button>
            ))}
          </div>
          <div role="radiogroup" aria-label="How it's counted" className="flex rounded-input border border-separator bg-card p-1">
            {(
              [
                ["days", "I tick it"],
                ["abstain", "Read from bank texts"],
              ] as const
            ).map(([k, label]) => (
              <button
                key={k}
                type="button"
                role="radio"
                aria-checked={kind === k}
                className={cn(segItemClass(kind === k), "flex-1 justify-center")}
                onClick={() => {
                  setKind(k);
                  if (k === "abstain") setPerWeek(7);
                }}
              >
                {label}
              </button>
            ))}
          </div>
          <div className="flex flex-col gap-1">
            <Label htmlFor="discipline-name">{kind === "abstain" ? "What you'll go without" : "What you'll do"}</Label>
            <Input
              id="discipline-name"
              value={name}
              maxLength={60}
              placeholder={kind === "abstain" ? "No food delivery" : "Gym"}
              onChange={(e) => setName(e.target.value)}
            />
          </div>
          {kind === "abstain" && (
            <div className="grid gap-3 sm:grid-cols-2">
              <div className="flex flex-col gap-1">
                <Label htmlFor="discipline-words">Shops to watch for</Label>
                <Input id="discipline-words" value={words} maxLength={200} placeholder="swiggy, zomato" onChange={(e) => setWords(e.target.value)} />
              </div>
              <div className="flex flex-col gap-1">
                <Label htmlFor="discipline-category">Or a category</Label>
                <Select id="discipline-category" value={category} onChange={(e) => setCategory(e.target.value)}>
                  <option value="">None</option>
                  {["shopping", "food", "entertainment", "travel", "groceries"].map((c) => (
                    <option key={c} value={c}>
                      {c[0].toUpperCase() + c.slice(1)}
                    </option>
                  ))}
                </Select>
              </div>
            </div>
          )}
          <div className="flex flex-wrap items-center justify-between gap-3">
            <Stepper
              variant="compact"
              label="Days a week"
              value={perWeek}
              min={1}
              max={7}
              onChange={setPerWeek}
              format={(n) => (n === 7 ? "Every day" : `${n} days a week`)}
            />
            <Button type="submit" variant="solid" disabled={!name.trim() || watchless || add.isPending}>
              Start it
            </Button>
          </div>
          <p className="m-0 text-body-sm text-muted-foreground">
            {kind === "abstain"
              ? "A day counts once it's over with no matching debit. It's only as good as your bank texts."
              : "Tap Check in on the days you do it. A week is kept once you reach its days."}
          </p>
        </form>
      )}
    </Dialog>
  );
}

// -------------------------------------------------------------------------------------------------
// Pre-commit a reward

const REWARD_IDEAS: { name: string; weeks: number; kind: DisciplineRewardKind; cost_paise: number }[] = [
  { name: "A lazy Sunday, no plans", weeks: 4, kind: "treat", cost_paise: 0 },
  { name: "Date jar wildcard", weeks: 4, kind: "wildcard", cost_paise: 0 },
  { name: "Back massage", weeks: 6, kind: "partner", cost_paise: 0 },
  { name: "New running shoes", weeks: 12, kind: "treat", cost_paise: 500_000 },
];

export function RewardDialog({ open, onClose, o }: { open: boolean; onClose: () => void; o: DisciplineOverview }) {
  const add = useAddDisciplineReward();
  const [name, setName] = useState("");
  const [forId, setForId] = useState("");
  const [weeks, setWeeks] = useState(4);
  const [kind, setKind] = useState<DisciplineRewardKind>("treat");
  const [cost, setCost] = useState("");
  const paise = kind !== "treat" || cost.trim() === "" ? 0 : toPaise(cost);
  const bad = paise === null || paise < 0;
  const ideas = REWARD_IDEAS.filter((i) => i.kind !== "partner" || o.partner_name);
  const submit = () => {
    if (!name.trim() || bad) return;
    add.mutate(
      { name: name.trim(), kind, discipline_id: forId || null, weeks_target: weeks, cost_paise: paise ?? 0 },
      {
        onSuccess: () => {
          setName("");
          setCost("");
          onClose();
        },
      },
    );
  };
  return (
    <Dialog open={open} onClose={onClose} title="Pre-commit a reward">
      {o.disciplines.length === 0 ? (
        <p className="m-0 text-body-md text-muted-foreground">Start a discipline first: a reward is for keeping one.</p>
      ) : (
        <form
          className="flex flex-col gap-4"
          onSubmit={(e) => {
            e.preventDefault();
            submit();
          }}
        >
          <div className="flex flex-wrap gap-1.5">
            {ideas.map((i) => (
              <button
                key={i.name}
                type="button"
                className={IDEA}
                onClick={() => {
                  setName(i.name);
                  setWeeks(i.weeks);
                  setKind(i.kind);
                  setCost(i.cost_paise > 0 ? paiseToInput(i.cost_paise) : "");
                }}
              >
                {i.name}
              </button>
            ))}
          </div>
          <div className="flex flex-col gap-1">
            <Label htmlFor="reward-name">Reward or privilege</Label>
            <Input id="reward-name" value={name} maxLength={60} placeholder="Sunday brunch out" onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="grid gap-3 sm:grid-cols-2">
            <div className="flex flex-col gap-1">
              <Label htmlFor="reward-for">For keeping</Label>
              <Select id="reward-for" value={forId} onChange={(e) => setForId(e.target.value)}>
                <option value="">Every discipline (full weeks)</option>
                {o.disciplines.map((d) => (
                  <option key={d.discipline_id} value={d.discipline_id}>
                    {d.name}
                  </option>
                ))}
              </Select>
            </div>
            <div className="flex flex-col gap-1">
              <Label htmlFor="reward-kind">Who gives it?</Label>
              <Select id="reward-kind" value={kind} onChange={(e) => setKind(e.target.value as DisciplineRewardKind)}>
                <option value="treat">I do (free, or from the fund)</option>
                <option value="wildcard">Date jar wildcard</option>
                {o.partner_name && <option value="partner">Owed by {o.partner_name}</option>}
              </Select>
            </div>
          </div>
          {kind === "treat" && (
            <div className="flex flex-col gap-1">
              <Label htmlFor="reward-cost">Cost from the discipline fund (optional)</Label>
              <MoneyInput id="reward-cost" value={cost} onChange={(e) => setCost(e.target.value)} aria-invalid={bad} />
            </div>
          )}
          <div className="flex flex-wrap items-center justify-between gap-3">
            <Stepper variant="compact" label="Weeks to keep" value={weeks} min={1} max={104} onChange={setWeeks} format={(n) => plural(n, "week")} />
            <Button type="submit" variant="solid" disabled={!name.trim() || bad || add.isPending}>
              Lock it in
            </Button>
          </div>
          <p className="m-0 text-body-sm text-muted-foreground">
            {kind === "wildcard"
              ? "Claimed, it lets you pick any slip from the jar instead of drawing one."
              : kind === "partner"
                ? `${o.partner_name} sees it once you claim it, and either of you marks it done.`
                : "Weeks count from today and needn't be in a row: a missed week only delays it."}
          </p>
        </form>
      )}
    </Dialog>
  );
}

// -------------------------------------------------------------------------------------------------
// Pre-committed milestones

function unlockLine(r: DisciplineReward, names: Map<string, string>): string {
  if (r.discipline_id === null) return `${plural(r.weeks_target, "full week")} (every discipline kept)`;
  return `${plural(r.weeks_target, "kept week")} of ${names.get(r.discipline_id) ?? "a discipline"}`;
}

const KIND_ICON: Record<DisciplineRewardKind, LucideIcon> = { treat: Gift, wildcard: Ticket, partner: HeartHandshake };

function kindLine(r: DisciplineReward, partner: string | null): string {
  if (r.kind === "wildcard") return "Pick any slip from the jar instead of drawing one";
  if (r.kind === "partner") return `Owed by ${partner ?? "your partner"}`;
  return r.cost_paise > 0 ? `${formatINR(r.cost_paise)} from the discipline fund` : "Free";
}

function MilestoneRow({ r, o, names }: { r: DisciplineReward; o: DisciplineOverview; names: Map<string, string> }) {
  const claim = useClaimDisciplineReward();
  const unclaim = useUnclaimDisciplineReward();
  const remove = useRemoveDisciplineReward();
  const done = useRewardDone();
  const navigate = useNavigate();
  const Icon = KIND_ICON[r.kind];
  const short = r.cost_paise - o.fund.balance_paise;
  const owed = r.kind === "partner" && r.state === "claimed" && !r.done_on;
  const ready = r.state === "earned";

  if (r.state === "locked") {
    return (
      <Panel as="li" className="flex flex-col gap-3 p-5">
        <div className="flex items-center justify-between gap-3">
          <div className="flex min-w-0 items-center gap-3">
            <span className={TILE} aria-hidden>
              <Icon className="h-5 w-5 text-muted-foreground" />
            </span>
            <div className="min-w-0">
              <h3 className="m-0 text-card-title text-foreground">{r.name}</h3>
              <p className="m-0 text-body-sm text-muted-foreground">
                {unlockLine(r, names)} · {kindLine(r, o.partner_name)}
              </p>
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <span className="font-mono text-label-md tabular-nums text-foreground">
              {r.progress} / {r.weeks_target} wks
            </span>
            <ConfirmButton size="sm" variant="ghost" aria-label={`Remove ${r.name}`} confirmLabel="Remove?" onConfirm={() => remove.mutate(r.reward_id)}>
              <X className="h-4 w-4" aria-hidden />
            </ConfirmButton>
          </div>
        </div>
        <Bar pct={(r.progress / r.weeks_target) * 100} accent="blue" className="h-2" />
      </Panel>
    );
  }

  return (
    <Panel
      as="li"
      className={cn("flex flex-col justify-between gap-4 p-5 sm:flex-row sm:items-center", ready && "border-accent-emerald/50", owed && "border-blush/50")}
    >
      <div className="flex min-w-0 items-start gap-3.5">
        <span className={TILE} aria-hidden>
          <Icon className={cn("h-5 w-5", ready ? "text-accent-emerald" : owed ? "text-blush" : "text-muted-foreground")} />
        </span>
        <div className="flex min-w-0 flex-col gap-1">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="m-0 text-card-title text-foreground">{r.name}</h3>
            {ready && <Chip className="bg-accent-emerald py-0.5 text-background">Unlocked</Chip>}
            {owed && <Chip className="bg-blush py-0.5 text-on-blush">Owed by {o.partner_name ?? "your partner"}</Chip>}
            {r.state === "claimed" && !owed && <Chip className="py-0.5">Claimed {r.claimed_on ? formatDay(r.claimed_on) : ""}</Chip>}
          </div>
          <p className="m-0 text-body-sm text-muted-foreground">
            {unlockLine(r, names)} · {kindLine(r, o.partner_name)}
          </p>
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-2">
        {ready &&
          (short > 0 ? (
            <span className="text-body-sm text-muted-foreground">{formatINR(short)} more in the fund</span>
          ) : r.kind === "wildcard" ? (
            <Button
              variant="solid"
              size="sm"
              disabled={claim.isPending}
              onClick={() =>
                claim.mutate(r.reward_id, {
                  onSuccess: () => {
                    toast.success("Pick any slip and plan it");
                    navigate("/joy/slips");
                  },
                })
              }
            >
              Claim &amp; pick a slip
            </Button>
          ) : (
            <ConfirmButton
              size="sm"
              variant="solid"
              confirmLabel={r.cost_paise > 0 ? `Tap again: ${formatINR(r.cost_paise)} from the fund` : "Tap again to claim"}
              onConfirm={() => claim.mutate(r.reward_id)}
            >
              {r.kind === "partner" ? `Claim from ${o.partner_name ?? "your partner"}` : "Claim it"}
            </ConfirmButton>
          ))}
        {owed && (
          <Button size="sm" variant="secondary" onClick={() => done.mutate(r.reward_id)}>
            Mark done
          </Button>
        )}
        {r.state === "claimed" && !r.done_on && (
          <Button size="sm" variant="ghost" onClick={() => unclaim.mutate(r.reward_id)}>
            Undo
          </Button>
        )}
      </div>
    </Panel>
  );
}

export function Milestones({ o, onAdd }: { o: DisciplineOverview; onAdd: () => void }) {
  const done = useRewardDone();
  const names = new Map(o.disciplines.map((d) => [d.discipline_id, d.name]));
  const order = (r: DisciplineReward) => (r.state === "earned" ? 0 : r.kind === "partner" && r.state === "claimed" && !r.done_on ? 1 : r.state === "locked" ? 2 : 3);
  const active = o.rewards.filter((r) => order(r) < 3).sort((a, b) => order(a) - order(b));
  const past = o.rewards.filter((r) => order(r) === 3);
  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-end justify-between gap-3">
        <div>
          <h2 className="m-0 text-section-title text-foreground">Pre-committed milestones</h2>
          <p className="m-0 text-body-sm text-muted-foreground">Chosen before you started: privileges, jar wildcards and rewards your partner gives.</p>
        </div>
        <Button size="sm" onClick={onAdd}>
          <Gift className="h-4 w-4" aria-hidden />
          Add
        </Button>
      </div>
      {o.owed_by_me.length > 0 && (
        <ul className="m-0 flex list-none flex-col gap-3 p-0">
          {o.owed_by_me.map((r) => (
            <Panel as="li" key={r.reward_id} className="flex items-center justify-between gap-4 border-blush/50 p-5">
              <div className="flex min-w-0 items-center gap-3.5">
                <span className={TILE} aria-hidden>
                  <HeartHandshake className="h-5 w-5 text-blush" />
                </span>
                <div className="min-w-0">
                  <h3 className="m-0 text-card-title text-foreground">{r.name}</h3>
                  <p className="m-0 text-body-sm text-muted-foreground">
                    {o.partner_name ?? "Your partner"} earned it {formatDay(r.claimed_on)}. You owe it.
                  </p>
                </div>
              </div>
              <Button size="sm" variant="secondary" onClick={() => done.mutate(r.reward_id)}>
                Mark done
              </Button>
            </Panel>
          ))}
        </ul>
      )}
      {active.length === 0 && o.owed_by_me.length === 0 ? (
        <Panel className="p-5">
          <p className="m-0 text-body-md text-muted-foreground">
            Decide now what keeping it earns you. Things you'd otherwise feel guilty about work best: a lazy morning, a jar wildcard,
            something your partner gives.
          </p>
        </Panel>
      ) : (
        <ul className="m-0 flex list-none flex-col gap-3 p-0">
          {active.map((r) => (
            <MilestoneRow key={r.reward_id} r={r} o={o} names={names} />
          ))}
        </ul>
      )}
      {past.length > 0 && (
        <div className="flex flex-col gap-2">
          <Eyebrow>Claimed</Eyebrow>
          <ul className="m-0 flex list-none flex-col gap-2 p-0">
            {past.map((r) => (
              <MilestoneRow key={r.reward_id} r={r} o={o} names={names} />
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

// -------------------------------------------------------------------------------------------------
// The star menu

const PERK_IDEAS = [
  { name: "Lazy morning, no plans", note: "No alarms, no errands before 11", stars: 2 },
  { name: "Skip a chore I hate", note: "Hand off the dishes or laundry once", stars: 3 },
  { name: "I choose tonight's film", note: "Full veto on movie night", stars: 2 },
];

export function StarMenu({ o }: { o: DisciplineOverview }) {
  const spend = useSpendPerk();
  const add = useAddPerk();
  const remove = useRemovePerk();
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [note, setNote] = useState("");
  const [cost, setCost] = useState(2);
  const s = o.stars;
  const mine = new Set(s.perks.map((p) => p.name.toLowerCase()));
  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-end justify-between gap-3">
        <div>
          <h2 className="m-0 text-section-title text-foreground">Star menu</h2>
          <p className="m-0 text-body-sm text-muted-foreground">1 ★ per kept week · spend on privileges you wrote yourself.</p>
        </div>
        <Chip className="text-label-md text-accent-amber" aria-label={`${s.balance} stars`}>
          <Star className="h-4 w-4 fill-current" aria-hidden />
          {s.balance}
        </Chip>
      </div>
      <Panel className="flex flex-col gap-3 p-5">
        {s.perks.length === 0 && !adding && (
          <p className="m-0 text-body-sm text-muted-foreground">Nothing on the menu yet. Write a few small privileges worth a week or two.</p>
        )}
        {s.perks.map((p) => (
          <div key={p.perk_id} className="flex items-center justify-between gap-3 rounded-input border border-separator bg-raised p-3">
            <div className="min-w-0">
              <h3 className="m-0 text-label-md text-foreground">{p.name}</h3>
              {p.note && <p className="m-0 text-body-sm text-muted-foreground">{p.note}</p>}
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <ConfirmButton
                size="sm"
                className="font-mono"
                disabled={p.stars > s.balance || spend.isPending}
                confirmLabel={`Tap again: ${p.stars} ★`}
                onConfirm={() => spend.mutate(p.perk_id)}
              >
                Spend {p.stars} ★
              </ConfirmButton>
              <ConfirmButton size="sm" variant="ghost" aria-label={`Remove ${p.name}`} confirmLabel="Remove?" onConfirm={() => remove.mutate(p.perk_id)}>
                <X className="h-4 w-4" aria-hidden />
              </ConfirmButton>
            </div>
          </div>
        ))}
        {adding ? (
          <form
            className="flex flex-col gap-3 border-t border-separator pt-3"
            onSubmit={(e) => {
              e.preventDefault();
              if (!name.trim()) return;
              add.mutate(
                { name: name.trim(), note: note.trim(), stars: cost },
                {
                  onSuccess: () => {
                    setName("");
                    setNote("");
                    setAdding(false);
                  },
                },
              );
            }}
          >
            <div className="flex flex-wrap gap-1.5">
              {PERK_IDEAS.filter((i) => !mine.has(i.name.toLowerCase())).map((i) => (
                <button
                  key={i.name}
                  type="button"
                  className={IDEA}
                  onClick={() => {
                    setName(i.name);
                    setNote(i.note);
                    setCost(i.stars);
                  }}
                >
                  {i.name}
                </button>
              ))}
            </div>
            <Input aria-label="Privilege" value={name} maxLength={60} placeholder="Lazy morning, no plans" onChange={(e) => setName(e.target.value)} />
            <Input aria-label="What it means" value={note} maxLength={140} placeholder="No alarms before 11 (optional)" onChange={(e) => setNote(e.target.value)} />
            <div className="flex flex-wrap items-center justify-between gap-3">
              <Stepper variant="compact" label="Stars" value={cost} min={1} max={50} onChange={setCost} format={(n) => `${n} ★`} />
              <div className="flex gap-2">
                <Button type="button" size="sm" variant="ghost" onClick={() => setAdding(false)}>
                  Cancel
                </Button>
                <Button type="submit" size="sm" disabled={!name.trim() || add.isPending}>
                  Add to menu
                </Button>
              </div>
            </div>
          </form>
        ) : (
          <Button size="sm" variant="secondary" className="self-start" onClick={() => setAdding(true)}>
            Add a privilege
          </Button>
        )}
        <div className="flex items-center justify-between gap-2 border-t border-separator pt-3 text-body-sm text-muted-foreground">
          <span>{plural(s.earned, "star")} earned in all</span>
          <span className="font-mono text-foreground">{s.spent} ★ spent</span>
        </div>
        {s.recent.length > 0 && (
          <ul className="m-0 flex list-none flex-col gap-1 p-0 text-body-sm text-muted-foreground">
            {s.recent.slice(0, 3).map((x) => (
              <li key={x.spend_id} className="flex justify-between gap-2">
                <span>{x.name}</span>
                <span className="font-mono">
                  {formatDay(x.spent_on)} · {x.stars} ★
                </span>
              </li>
            ))}
          </ul>
        )}
      </Panel>
    </div>
  );
}

// -------------------------------------------------------------------------------------------------
// The fund

/** The fund's starting suggestion: ₹1,000 a month from savings. */
const SUGGESTED_MONTHLY_PAISE = 100_000;

export function FundCard({ fund }: { fund: DisciplineFund }) {
  const save = useSetDisciplineFund();
  const [text, setText] = useState(paiseToInput(fund.monthly_paise ?? SUGGESTED_MONTHLY_PAISE));
  const paise = toPaise(text);
  const bad = paise === null || paise < 0;
  return (
    <Panel className="flex flex-col gap-4 p-5">
      <SectionHead title="Discipline fund" note={fund.monthly_paise === null ? "Not set up" : `${formatINR(fund.monthly_paise)} a month`} />
      <p className="m-0 text-body-sm text-muted-foreground">
        Set aside from your savings each month, apart from the monthly reward fund. It stays in the reserve, and spare money there
        leaves it alone. Rewards with a cost are paid from here.
      </p>
      <div className="grid grid-cols-3 gap-3">
        {(
          [
            ["Holds", fund.balance_paise],
            ["Put in", fund.paid_in_paise],
            ["Spent", fund.spent_paise],
          ] as const
        ).map(([label, v]) => (
          <div key={label}>
            <Eyebrow>{label}</Eyebrow>
            <p className="m-0 font-mono text-metric-md tabular-nums text-foreground">{formatINR(v)}</p>
          </div>
        ))}
      </div>
      <form
        className="flex items-end gap-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (!bad && paise !== null) save.mutate(paise);
        }}
      >
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <Label htmlFor="fund-monthly">From savings each month</Label>
          <MoneyInput id="fund-monthly" value={text} onChange={(e) => setText(e.target.value)} aria-invalid={bad} />
        </div>
        <Button type="submit" disabled={bad || save.isPending}>
          {fund.monthly_paise === null ? "Start the fund" : "Save"}
        </Button>
      </form>
    </Panel>
  );
}

