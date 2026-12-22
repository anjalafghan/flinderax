import { CardsSkeleton } from "@/components/ui/skeleton";
import { useState } from "react";
import { Link } from "react-router-dom";

import { AskForm } from "@/components/ui/ask-form";
import { Input } from "@/components/ui/input";
import { PageTitle } from "@/components/ui/page-title";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { inr } from "@/money/format";
import { paiseToInput } from "@/utils/money";
import type { TreatOut, TreatsOut } from "@/services/generated";
import { useArchiveTreat, useCancelTreat, useEnjoy, useSaveTreat, useTreatBudget, useTreatMoved, useTreatSettings, useTreats } from "./goodWeek";

function Jar({ t }: { t: TreatsOut }) {
  const budget = useTreatBudget();
  const settings = useTreatSettings();
  const j = t.jar;
  return (
    <Panel className="flex flex-col gap-3">
      <SectionHead as="h3" title="Treat jar" note={j.on ? `${j.good_weeks_this_period} good weeks this month` : "Off"} />
      <p className="m-0 font-mono text-section-title tabular-nums">{inr(j.unlocked_paise)} unlocked</p>
      <p className="m-0 text-body-sm text-muted-foreground">
        {inr(j.balance_paise)} in the jar · {inr(j.locked_paise)} locked · {inr(j.line_paise)} this month
      </p>
      <ol aria-label="How it unlocks" className="m-0 flex list-none flex-col gap-2 p-0 text-body-sm">
        {[
          "Each month a little of your savings goes in the jar.",
          "Every good week unlocks a quarter of it. A good week meets two of three: gym, eating healthy, within means.",
          "When a treat's cost is unlocked, “Enjoy it” shows next to it.",
        ].map((step, i) => (
          <li key={step} className="flex gap-3">
            <span className="font-mono text-muted-foreground">{i + 1}</span>
            {step}
          </li>
        ))}
      </ol>
      {j.on && (
        <p className="m-0 text-body-md">
          {j.good_weeks_this_period >= 4 ? "All four good weeks are in: this month's money is unlocked." : `${j.good_weeks_this_period} of 4 good weeks so far. The next one unlocks more.`}{" "}
          <Link to="/me/week" className="font-semibold text-foreground underline underline-offset-4">
            See this week
          </Link>
        </p>
      )}
      <ul className="m-0 flex list-none flex-col gap-1 p-0 text-body-sm">
        {j.how.terms.map((term) => (
          <li key={term.label} className="flex justify-between">
            <span>{term.label}</span>
            <span className="font-mono tabular-nums">{inr(term.paise)}</span>
          </li>
        ))}
      </ul>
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
      {settings.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {settings.error.message}
        </p>
      )}
      <div>
        <button type="button" className={pillClass} disabled={settings.isPending} onClick={() => settings.submit({ on: !j.on })}>
          {j.on ? "Turn it off" : "Start the treat jar"}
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
      <select value={kind} onChange={(e) => setKind(e.target.value as "money" | "free")} className="min-h-11 rounded-input border border-separator bg-card px-3 text-body-md text-foreground">
        <option value="money">Costs money</option>
        <option value="free">Free</option>
      </select>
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
      <div className="flex items-center justify-between gap-3">
        <div>
          <p className="m-0 text-body-md">{t.name}</p>
          <p className="m-0 text-body-sm text-muted-foreground">
            {t.cost_paise != null ? inr(t.cost_paise) : "Free"}
            {t.state !== "unlocked" && ` · ${t.state.locked}`}
          </p>
        </div>
        <div className="flex gap-2">
          {t.state === "unlocked" && (
            <button type="button" data-enjoy className={pillClass} disabled={enjoy.isPending} onClick={() => enjoy.submit({ treat_id: t.id, expect_unlocked_paise: unlocked })}>
              Enjoy it
            </button>
          )}
          <button type="button" className={pillClass} onClick={() => setEditing((e) => !e)}>
            Edit
          </button>
          <button type="button" className={pillClass} disabled={archive.isPending} onClick={() => archive.submit({ treat_id: t.id })}>
            Put away
          </button>
        </div>
      </div>
      {enjoy.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {enjoy.error.message}
        </p>
      )}
      {editing && <TreatForm editing={t} done={() => setEditing(false)} />}
    </li>
  );
}

/** Treats: the jar, the proposal, the list, and money treats waiting to be moved. */
export function Treats() {
  const treats = useTreats();
  const moved = useTreatMoved();
  const cancel = useCancelTreat();
  const t = treats.data;
  if (!t) return treats.isPending ? <CardsSkeleton label="Loading treats" /> : null;
  return (
    <section aria-label="Treats" className="flex flex-col gap-4">
      <PageTitle title="Treats" />
      <Jar t={t} />
      {t.open.map((o) => (
        <Panel key={o.claim_id} as="div" className="flex flex-col gap-2">
          <p className="m-0 text-body-md">{o.move_text ?? `${o.name}: enjoyed`}</p>
          <div className="flex gap-2">
            {o.take_back_id && (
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
      <Panel className="flex flex-col gap-2">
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
