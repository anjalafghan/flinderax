import { CardsSkeleton } from "@/components/ui/skeleton";
import { useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Link } from "react-router-dom";
import { Eyebrow, Panel, PillLink, BackLink, pillClass } from "@/components/ui/panel";
import { cn } from "@/utils/cn";
import type { PlanningOut } from "@/services/generated";
import { usePlan } from "../api";
import { inr, monthAndYear } from "../format";
import { months, usePlanning } from "./usePlanning";
import { Editor } from "./Editor";

function Line({ title, value }: { title: string; value: number | string }) {
  return (
    <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 border-b border-separator py-2 text-body-sm last:border-0">
      <dt className="text-muted-foreground">{title}</dt>
      <dd className="font-mono tabular-nums">{typeof value === "number" ? inr(value) : value}</dd>
    </div>
  );
}

function Card({ title, note, children }: { title: string; note: string; children: ReactNode }) {
  return (
    <Panel className="flex min-w-0 flex-col gap-3">
      <h2 className="text-card-title">{title}</h2>
      <p className="text-body-sm text-muted-foreground">{note}</p>
      {children}
    </Panel>
  );
}

/** A part with nothing entered yet: one line and the way to fill it in, instead of a table of zeros. */
function Unset({ title, says, act, onEdit }: { title: string; says: string; act: string; onEdit: () => void }) {
  return (
    <Panel className="flex flex-wrap items-center justify-between gap-3">
      <div className="flex min-w-0 flex-col gap-1">
        <h2 className="text-card-title">{title}</h2>
        <p className="text-body-sm text-muted-foreground">{says}</p>
      </div>
      <button type="button" className={cn(pillClass, "min-h-11")} onClick={onEdit}>
        {act}
      </button>
    </Panel>
  );
}

function StepText({ n, text }: { n: number; text: string }) {
  return (
    <>
      <span className="font-mono text-muted-foreground">{String(n).padStart(2, "0")}</span>
      <span className="min-w-0 flex-1">{text}</span>
      <span aria-hidden className="text-muted-foreground">
        →
      </span>
    </>
  );
}

const stepClass = "flex min-h-11 w-full items-center gap-3 py-3 text-left text-body-md text-foreground no-underline hover:underline";

function Results({ data, onEdit }: { data: PlanningOut; onEdit: (part: string) => void }) {
  const { review: r, profile: f, history } = data;
  const { wealth: w, runway: u, retirement: t } = r;
  const plan = usePlan().data;
  const noCover = f.policies.length === 0 && r.policies.every((x) => !x.required_paise && !x.personal_paise && !x.employer_paise);
  const noTax = !f.tax_year && !f.tax_due && ![f.tax_estimate, f.tds, f.advance].some(Number);
  const noAge = !f.age || !Number(f.retirement_spend);
  const b = plan?.budget;
  const prior = history.find((h) => h.month < w.month);
  const latest = history.find((h) => h.month === w.month);
  const progress = Math.min(100, (100 * u.emergency_paise) / Math.max(1, u.target_paise));
  return (
    <>
      <Panel className="grid gap-6 md:grid-cols-2">
        <div className="flex flex-col gap-3">
          <Eyebrow dot={u.gap_paise ? "blue" : "emerald"}>Emergency cover</Eyebrow>
          <div className="text-4xl font-semibold tracking-tight tabular-nums md:text-5xl">{months(u.months)}</div>
          <div className="h-2 overflow-hidden rounded-full bg-fill">
            <div className="h-full rounded-full bg-foreground" style={{ width: `${progress}%` }} />
          </div>
          <p className="text-body-sm">
            {Number(f.essentials) ? u.status : "Provisional"} · {inr(u.emergency_paise)} of {inr(u.target_paise)} for {f.target_months}{" "}
            months
          </p>
          {!Number(f.essentials) && (
            <p className="text-body-sm text-accent-red">
              Only recorded needs and card instalments are included until you confirm essential costs.
            </p>
          )}
          <dl>
            <Line title="Essential expenses per month" value={u.essential_paise} />
            <Line title="Normal monthly budget" value={u.lifestyle_paise} />
            <Line title="Lifestyle cover" value={months(u.lifestyle_months)} />
            <Line title="Emergency fund gap" value={u.gap_paise} />
          </dl>
          <p className="text-body-sm text-muted-foreground">
            Includes backed Emergency goals and selected accessible deposits. Other goals and card reserves are excluded.
          </p>
          <PillLink to="/money/goals" className="min-h-11 self-start">
            Review goals
          </PillLink>
        </div>
        <div className="flex flex-col gap-3">
          <Eyebrow>What needs attention</Eyebrow>
          <ol className="divide-y divide-separator">
            {r.actions.map((a, j) => (
              <li key={j}>
                {a.to.startsWith("#") ? (
                  <button type="button" className={stepClass} onClick={() => onEdit(a.to.slice(1))}>
                    <StepText n={j + 1} text={a.text} />
                  </button>
                ) : (
                  <Link to={a.to} viewTransition className={stepClass}>
                    <StepText n={j + 1} text={a.text} />
                  </Link>
                )}
              </li>
            ))}
          </ol>
          {!r.actions.length && <p>No flagged gaps in the figures entered.</p>}
          <PillLink to="/money" className="min-h-11 self-start">
            Review obligations
          </PillLink>
        </div>
      </Panel>
      <div className="grid gap-4 lg:grid-cols-2">
        <Card
          title="Balance sheet"
          note="Live account balances plus your other assets, less card bills, estimated unbilled loan principal, tax and other debt. Includes shared money held in your accounts."
        >
          <dl>
            <Line title="Assets" value={w.assets_paise} />
            <Line title="Liabilities" value={w.debt_paise} />
            <Line title="Of which card debt" value={w.cards_paise} />
            <Line title="Net worth" value={w.net_paise} />
            <Line title="Accessible cash less liabilities" value={w.liquid_net_paise} />
            <Line title="Investments" value={w.invested_paise} />
            <Line title="Retirement assets" value={w.retirement_paise} />
            {latest?.flows && (
              <>
                <Line title="Invested / withdrawn" value={`₹${latest.flows.invested} / ₹${latest.flows.withdrawn}`} />
                {latest.investment_change_paise != null && (
                  <Line title="Investment change excluding transfers" value={latest.investment_change_paise} />
                )}
                <Line title="Loan principal / interest paid" value={`₹${latest.flows.principal} / ₹${latest.flows.interest}`} />
              </>
            )}
            {prior && <Line title={`Net change since ${monthAndYear(prior.month)}`} value={w.net_paise - prior.net_paise} />}
          </dl>
          <details>
            <summary className="min-h-11 cursor-pointer py-3 text-body-sm">Monthly net worth · {history.length} saved</summary>
            <p className="text-body-sm text-muted-foreground">
              One snapshot per month. Saving again updates that month. Investment change excludes reported deposits and withdrawals.
              Missing transfers or stale prices affect the result.
            </p>
            <dl>
              {history.map((h) => (
                <Line key={h.month} title={monthAndYear(h.month)} value={h.net_paise} />
              ))}
            </dl>
          </details>
        </Card>
        <Card
          title="Monthly commitments"
          note="Budgeted amounts. Debt service and spending set aside for later are shown separately from investment transfers."
        >
          {b && (
            <dl>
              <Line title="Own monthly income" value={b.income_paise - b.partner_paise} />
              <Line title="Fixed savings transfers, including RDs" value={b.sip_paise} />
              <Line title="Card instalments" value={b.card_emis_paise} />
              <Line
                title="Emergency contributions"
                value={b.goals.filter((g) => g.emergency).reduce((n, g) => n + g.this_month_paise, 0)}
              />
              <Line
                title="Other need goals"
                value={b.goals.filter((g) => !g.emergency && g.bucket === "needs").reduce((n, g) => n + g.this_month_paise, 0)}
              />
              <Line title="Want goals" value={b.wants_goals_paise} />
              <Line title="Unassigned savings" value={b.plain_savings_paise} />
              <Line title="Room after essentials and commitments" value={r.budget_margin_paise} />
            </dl>
          )}
          <p className="text-body-sm text-muted-foreground">
            Monthly room is a planning estimate before flexible personal spending. Use Today for cash available now.
          </p>
        </Card>
        {noCover ? (
          <Unset title="Insurance" says="No cover or targets entered yet." act="Add your cover" onEdit={() => onEdit("insurance")} />
        ) : (
        <Card
          title="Insurance"
          note="Independent and employer cover are shown separately. Check overlaps, deductibles and policy terms before relying on combined limits."
        >
          {r.policies.map((x) => (
            <div key={x.kind}>
              <strong className="capitalize">{x.kind}</strong>
              <dl>
                <Line title="Personal / employer" value={inr(x.personal_paise) + " / " + inr(x.employer_paise)} />
                <Line title="Target / gap" value={x.required_paise ? inr(x.required_paise) + " / " + inr(x.gap_paise) : "No target"} />
              </dl>
            </div>
          ))}
          {f.policies.map((x, j) => (
            <p key={j} className="break-words text-body-sm">
              {x.name} · {x.kind} · {x.renewal || "Renewal unknown"} · ₹{x.premium}/year · Deductible ₹{x.deductible} {x.terms}
            </p>
          ))}
        </Card>
        )}
        {noTax ? (
          <Unset title="Tax reserve" says="No tax estimate entered yet." act="Add an estimate" onEdit={() => onEdit("tax")} />
        ) : (
        <Card
          title="Tax reserve"
          note="Review quarterly against your tax statement and payroll. This is a manual estimate. Update payments here after settlement to release the hold."
        >
          <dl>
            <Line title="Tax year" value={f.tax_year || "Unset"} />
            <Line title="Estimated annual tax" value={"₹" + f.tax_estimate} />
            <Line title="Paid and expected TDS" value={"₹" + f.tds} />
            <Line title="Other tax paid" value={"₹" + f.advance} />
            <Line title="Tax set aside in budget" value={r.tax_paise} />
            <Line title="Next payment or review" value={f.tax_due || "Unset"} />
          </dl>
          <p className="text-body-sm">
            Reconcile taxable salary, bonuses, interest and realised gains against your current tax statement. Enter the resulting
            estimate once.
          </p>
        </Card>
        )}
      </div>
      {noAge ? (
        <Unset title="Retirement outlook" says="Enter your age and what you would spend a month." act="Fill these in" onEdit={() => onEdit("retirement")} />
      ) : (
      <Card
        title="Retirement outlook"
        note="Illustrative projections in future rupees. Nominal annual rates are divided by 12. Expenses rise with inflation. Contributions arrive at month end and withdrawals start at retirement."
      >
        {t ? (
          <div className="grid gap-5 md:grid-cols-2">
            <dl>
              <Line title={`First month at ${f.retire}`} value={t.first_month_paise} />
              <Line title={`Required through ${f.through}`} value={t.required_paise} />
              <Line title="Projected assets" value={t.projected_paise} />
              <Line title="Starting monthly investment needed" value={t.required_monthly_paise} />
              <Line title="Monthly gap" value={t.gap_paise} />
              <Line title="Earliest fully funded age" value={t.earliest_age?.toString() ?? "Beyond horizon"} />
            </dl>
            <div>
              <strong>What if?</strong>
              <dl>
                <Line title="With a 5% annual contribution increase" value={t.step_up_paise} />
                <Line title={`Invest ₹${f.extra_income} more each month`} value={t.raised_paise} />
                <Line title={`Future value forgone spending ₹${f.purchase} now`} value={t.purchase_cost_paise} />
              </dl>
              <p className="mt-4 text-body-sm text-muted-foreground">
                Inflation {f.inflation_bps / 100}% · Returns {f.return_bps / 100}% before and {f.pension_bps / 100}% after retirement ·
                Annual step {f.step_bps / 100}%. Each retirement age assumes your pension begins at that age.
              </p>
            </div>
          </div>
        ) : (
          <p>Projection exceeds the supported range. Review the assumptions.</p>
        )}
      </Card>
      )}
      <Card
        title="Stress tests"
        note="Independent scenarios using the saved assumptions. Income shocks use monthly targets. Job loss assumes only essentials continue. Unset values can understate the gaps."
      >
        {r.scenarios.map((x) => (
          <details key={x.name} className="border-t border-separator">
            <summary className="min-h-11 cursor-pointer py-3 text-body-md">
              {x.name}{" "}
              <span className={x.gap_paise ? "font-semibold text-accent-red" : "text-muted-foreground"}>
                {" "}
                · {x.needs_inputs && !x.gap_paise ? "Needs inputs" : x.gap_paise ? inr(x.gap_paise) + " gap" : "No modelled gap"}
              </span>
            </summary>
            <p className="mb-2 text-body-sm">
              Impact {inr(x.impact_paise)}
              {x.needs_inputs && " · Incomplete assumptions"}
              {x.first_short && " · First gap " + x.first_short}
            </p>
            <p className="text-body-sm text-muted-foreground">{x.response}</p>
            {x.needs_inputs && (
              <button type="button" className={cn(pillClass, "my-3 min-h-11")} onClick={() => onEdit("safety")}>
                Fill in what is missing
              </button>
            )}
          </details>
        ))}
      </Card>
    </>
  );
}

export default function PlanningPage() {
  const { data, error } = usePlanning();
  /** The part of the assumptions open for editing; "" is the whole form from its top. */
  const [editing, edit] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1100px] flex-col gap-5 px-4 py-6 md:px-8 md:py-8">
      <BackLink to="/money/budget">Budget</BackLink>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-page-title">Financial review</h1>
        {data && editing === null && (
          <Button
            onClick={() => {
              edit("");
              setSaved(false);
            }}
          >
            Edit assumptions
          </Button>
        )}
      </div>
      {error && <p role="alert">{error.message}</p>}
      {saved && <p role="status">Saved this month’s review.</p>}
      {!data && !error && <CardsSkeleton label="Loading the review" />}
      {data &&
        (editing !== null ? (
          <Panel>
            <Editor
              initial={data}
              at={editing}
              close={(ok) => {
                edit(null);
                setSaved(ok);
                window.scrollTo(0, 0);
              }}
            />
          </Panel>
        ) : (
          <Results
            data={data}
            onEdit={(part) => {
              edit(part);
              setSaved(false);
            }}
          />
        ))}
    </main>
  );
}
