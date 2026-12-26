import { Sheet } from "@/components/ui/sheet";
import { ConfirmButton } from "@/components/ui/confirm-button";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { useState } from "react";
import { Link } from "react-router-dom";

import { AskForm } from "@/components/ui/ask-form";
import { Input } from "@/components/ui/input";
import { PageTitle } from "@/components/ui/page-title";
import { Bar, Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { inr, shortDate } from "@/money/format";
import { paiseToInput } from "@/utils/money";
import type { TreatOut, TreatsOut } from "@/services/generated";
import { MonthlyPractice } from "./Practice";
import { useArchiveTreat, useCancelTreat, useEnjoy, useSaveTreat, useTreatBudget, useTreatMoved, useTreatSettings, useTreats } from "./goodWeek";

function Jar({ t }: { t: TreatsOut }) {
  const budget = useTreatBudget();
  const settings = useTreatSettings();
  const j = t.jar;
  return (
    <Panel className="flex flex-col gap-3">
      <SectionHead as="h3" title="Treat jar" note={t.starts_on ? "Starts " + shortDate(t.starts_on) : j.on ? "On" : "Off"} />
      <p className="m-0 font-metric text-section-title tabular-nums">{inr(t.available_paise)} unlocked</p>
      {t.shortfall_paise > 0 && <p role="status" className="m-0 text-body-sm text-accent-amber">A savings correction left {inr(t.shortfall_paise)} to cover. Check your transfers. Future deposits cover this first.</p>}
      {j.unlocked_paise > t.available_paise && <p role="status" className="m-0 text-body-sm">{inr(j.unlocked_paise)} earned in total. The reserve can cover {inr(t.available_paise)} today.</p>}
      <p className="m-0 text-body-sm text-muted-foreground">
        {inr(j.balance_paise)} in the jar · {inr(j.locked_paise)} locked
      </p>
      {(j.on || j.budget_paise > 0) && <>
        <div className="flex flex-wrap justify-between gap-1 text-label-sm">
          <span>Through the last completed week</span>
          <span className="font-mono">{t.earned_percent}% earned</span>
        </div>
        <Bar id="treat-jar" pct={t.earned_percent} accent="emerald" />
        <p className="m-0 text-body-sm">{inr(t.filled_paise)} added of {inr(j.line_paise)} planned this period. {j.line_paise === 0 ? "Savings priorities or a paused budget leave no new money here." : t.filled_paise === 0 ? "Your savings transfer funds the jar." : ""}</p>
      </>}
      <p className="m-0 text-body-sm">
        Gym, healthy eating and staying within budget each count. A full good week meets all three.
      </p>
      <div className="grid grid-cols-3 gap-2" aria-label="Share of the period budget earned per week">
        {[5,15,25].map((pct,i) => <div key={pct} className="flex flex-col gap-1 rounded-input bg-raised p-3">
          <span className="text-label-sm">{i + 1} of 3</span>
          <strong className="font-metric text-section-title">{pct}%</strong>
        </div>)}
      </div>
      <p className="m-0 text-body-sm text-muted-foreground">Log at least one gym or healthy day for credit. The week counts when it ends. You can earn up to 100% each period and spend only what’s really saved.</p>
      <Link to="/me/week" className="inline-flex min-h-11 items-center self-start text-body-sm font-semibold underline underline-offset-4">See this week</Link>
      <details className="text-body-sm">
        <summary className="min-h-11 cursor-pointer py-3">Where the money goes</summary>
        <p>Up to ₹1,000 comes from savings after safety minimums until your safety net is full. Joy asks before changing the budget. Locked money goes to needs or savings after the last week is final. Earned money carries up to three budgets.</p>
        <ul className="m-0 flex list-none flex-col gap-1 p-0">
          {j.how.terms.map((term) => (
            <li key={term.label} className="flex justify-between">
              <span>{term.label}</span>
              <span className="font-mono tabular-nums">{inr(term.paise)}</span>
            </li>
          ))}
        </ul>
      </details>
      {j.proposal && (
        <div className="flex flex-col gap-2 rounded-card border border-separator bg-raised p-3">
          <p className="m-0 text-body-md">{j.proposal.text}</p>
          <div className="flex gap-2">
            <button type="button" className={pillClass} disabled={budget.isPending} onClick={() => budget.submit({ answer: "approve", paise: j.proposal!.paise })}>
              Approve
            </button>
            <button type="button" className={pillClass} disabled={budget.isPending} onClick={() => budget.submit({ answer: "decline", paise: j.proposal!.paise })}>
              Not now
            </button>
          </div>
        </div>
      )}
      {budget.error && <p role="alert" className="text-body-sm text-accent-red">{budget.error.message}</p>}
      {settings.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {settings.error.message}
        </p>
      )}
      <p className="m-0 text-body-sm text-muted-foreground">
        {t.starts_on ? "Scheduled for your next period. Nothing moves today." : j.on ? "Pausing keeps earned money and any budget already fixed this period." :
          j.budget_paise > 0 ? "This period is already fixed. Future deposits are off." : "Start or resume at ₹1,000 per period. A new jar begins " + shortDate(t.next_period) + "."}
      </p>
      <div>
        <button type="button" className={pillClass} disabled={settings.isPending} onClick={() => settings.submit({ on: !j.on && !t.starts_on })}>
          {t.starts_on ? "Cancel scheduled start" : j.on ? "Turn it off" : "Start the treat jar"}
        </button>
      </div>
    </Panel>
  );
}

const field = "flex flex-col gap-1 text-label-sm text-muted-foreground";

/** The form for a new treat, or for `editing`. */
function TreatForm({ editing, done }: { editing?: TreatOut; done: () => void }) {
  const save = useSaveTreat(!!editing);
  const [name, setName] = useState(editing?.name ?? "");
  const [kind, setKind] = useState<"money" | "free">(editing?.kind ?? "money");
  const [cost, setCost] = useState(editing?.cost_paise != null ? paiseToInput(editing.cost_paise) : "");
  const [weeks, setWeeks] = useState(editing?.unlock_weeks ? String(editing.unlock_weeks) : "");
  const [jar, setJar] = useState(editing?.unlock_jar_paise != null ? paiseToInput(editing.unlock_jar_paise) : "");
  const submit = () =>
    save.submit(
      {
        ...(editing ? { treat_id: editing.id } : {}),
        name,
        kind,
        ...(kind === "money" ? { cost } : {}),
        ...(weeks ? { unlock_weeks: Number(weeks) } : {}),
        ...(kind === "free" && jar ? { unlock_jar: jar } : {}),
      },
      () => done(),
    );
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
    >
      <label className={field}>
        Treat name
        <Input value={name} onChange={(e) => setName(e.target.value)} />
      </label>
      <label className={field}>
        Kind
      <Select value={kind} onChange={(e) => setKind(e.target.value as "money" | "free")}>
        <option value="money">Costs money</option>
        <option value="free">Free</option>
      </Select>
      </label>
      {kind === "money" && (
        <label className={field}>
          Cost in rupees
          <Input inputMode="decimal" value={cost} onChange={(e) => setCost(e.target.value)} />
        </label>
      )}
      <label className={field}>
        Good weeks it waits for (optional)
        <Input inputMode="numeric" value={weeks} onChange={(e) => setWeeks(e.target.value)} />
      </label>
      {kind === "free" && (
        <label className={field}>
          Rupees in the jar it waits for (optional)
          <Input inputMode="decimal" value={jar} onChange={(e) => setJar(e.target.value)} />
        </label>
      )}
      {save.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {save.error.message}
        </p>
      )}
      <button type="submit" className={pillClass} disabled={save.isPending}>
        {editing ? "Save" : "Add treat"}
      </button>
    </form>
  );
}

function TreatRow({ t, unlocked }: { t: TreatOut; unlocked: number }) {
  const enjoy = useEnjoy();
  const archive = useArchiveTreat();
  const [editing, setEditing] = useState(false);
  return (
    <li aria-label={t.name} className="flex flex-col gap-2 border-b border-separator py-2 last:border-b-0">
      <div className="flex flex-wrap items-center justify-between gap-3 [overflow-wrap:anywhere]">
        <button
          type="button"
          className="flex min-h-11 min-w-0 flex-1 flex-col justify-center text-left hover:bg-raised"
          onClick={() => setEditing(true)}
        >
          <span className="text-body-md">{t.name}</span>
          <span className="text-body-sm text-muted-foreground">
            {t.cost_paise != null ? <span className="font-mono">{inr(t.cost_paise)}</span> : "Free"}
            {t.state !== "unlocked" && ` · ${t.state.locked}`}
          </span>
        </button>
        {t.state === "unlocked" && (
          <button type="button" data-enjoy className={pillClass} disabled={enjoy.isPending} onClick={() => enjoy.submit({ treat_id: t.id, expect_unlocked_paise: unlocked })}>
            Enjoy it
          </button>
        )}
      </div>
      {enjoy.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {enjoy.error.message}
        </p>
      )}
      {editing && (
        <Sheet title={`Edit ${t.name}`} onClose={() => setEditing(false)}>
          <TreatForm editing={t} done={() => setEditing(false)} />
          <div className="border-t border-separator pt-4">
            {archive.error && <p role="alert" className="text-body-sm text-accent-red">{archive.error.message}</p>}
            <ConfirmButton className="min-h-11" disabled={archive.isPending} confirmLabel="Put this treat away?" onConfirm={() => archive.submit({ treat_id: t.id }, () => setEditing(false))}>
              Put away
            </ConfirmButton>
          </div>
        </Sheet>
      )}
    </li>
  );
}

/** Treats: the jar, the proposal, the list, and money treats waiting to be moved. */
export function Treats() {
  const treats = useTreats();
  const moved = useTreatMoved();
  const cancel = useCancelTreat();
  const t = treats.data;
  if (!t) return treats.isPending ? <CardsSkeleton label="Loading treats" /> : <p role="alert">Couldn’t load Treats. <button className={pillClass} onClick={() => void treats.refetch()}>Retry</button></p>;
  return (
    <section aria-label="Treats" className="flex flex-col gap-4">
      <PageTitle title="Treats" />
      <MonthlyPractice />
      {(moved.error || cancel.error) && <p role="alert" className="text-body-sm text-accent-red">{(moved.error ?? cancel.error)?.message}</p>}
      {t.open.map((o) => (
        <Panel key={o.claim_id} as="div" className="flex flex-col gap-2">
          <p className="m-0 text-body-md">{o.move_text ?? (o.take_back_id ? o.name + " · Check your reserve before moving this money." : o.name + " · enjoyed")}</p>
          <div className="flex gap-2">
            {o.take_back_id && o.move_text && (
              <button type="button" className={pillClass} disabled={moved.isPending} onClick={() => moved.submit({ take_back_id: o.take_back_id! })}>
                I moved it
              </button>
            )}
            <button type="button" className={pillClass} disabled={cancel.isPending} onClick={() => cancel.submit({ claim_id: o.claim_id })}>
              Cancel
            </button>
          </div>
        </Panel>
      ))}
      <Jar t={t} />
      <Panel className="flex flex-col gap-2">
        <SectionHead title="Your treats" />
        {!t.treats.length && <p className="m-0 text-body-sm">Try a free movie night after one good week, or save for a dinner. A free treat can depend on weeks alone.</p>}
        <ul className="m-0 list-none p-0">
          {t.treats.map((x) => (
            <TreatRow key={x.id} t={x} unlocked={t.jar.unlocked_paise} />
          ))}
        </ul>
        <AskForm label="Add a treat">{(close) => <TreatForm done={close} />}</AskForm>
      </Panel>
    </section>
  );
}
