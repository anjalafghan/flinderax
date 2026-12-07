import { useState } from "react";
import { Link, useLocation, useNavigate } from "react-router-dom";
import { Plus, Trash2 } from "lucide-react";

import { planApi } from "@/services/api";
import type { Account, Income } from "@/services/types";
import {
  keys,
  useAccounts,
  useCommitments,
  useIncomes,
  usePlannerMutation,
  useResetSettings,
  useSettings,
  useSummary,
} from "@/hooks/usePlanner";
import { ResetButton } from "@/components/ui/reset-button";
import { Header } from "@/components/layout/Header";
import { AffordPanel } from "@/components/feature/AffordPanel";
import { BillsPanel } from "@/components/feature/BillsPanel";
import { GoalsPanel } from "@/components/feature/GoalsPanel";
import { AccountSelect } from "@/components/feature/AccountSelect";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { InfoTip } from "@/components/ui/info-tip";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import {
  formatINR,
  formatPercent,
  paiseToInput,
  parseAmountOrPercent,
  toPaise,
} from "@/utils/money";
import { ordinal, parseDay } from "@/utils/dates";
import { accountName } from "@/utils/planner";
import { checkDatedAmount } from "@/utils/validate";
import { cn } from "@/utils/cn";
import { GuidanceCard } from "@/components/feature/GuidanceCard";
import { ScrollFade } from "@/components/ui/scroll-fade";
import { segBarClass, segItemClass, segRowClass } from "@/components/ui/segmented";
import { PageMain } from "@/components/layout/PageMain";
import { AddPaymentDialog, FixedPayments } from "@/components/feature/fixed/FixedPayments";


// ---------- income ----------

function IncomeSection({ accounts }: { accounts: Account[] }) {
  const { data: incomes } = useIncomes();
  const [f, setF] = useState({ label: "", amount: "", day: "", account: "" });
  const [error, setError] = useState<string | null>(null);
  const create = usePlannerMutation(planApi.createIncome, [keys.incomes], {
    success: "Income added. Nice!",
  });
  const remove = usePlannerMutation(planApi.removeIncome, [keys.incomes], {
    success: "Income removed",
  });

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const checked = checkDatedAmount(f);
    if (!checked.ok) return setError(checked.error);
    setError(null);
    create.mutate(
      {
        label: checked.label,
        amount_paise: checked.amount_paise,
        day_of_month: checked.day_of_month,
        account_id: f.account || null,
      },
      {
        onSuccess: () => setF({ label: "", amount: "", day: "", account: "" }),
      },
    );
  };

  return (
    <Card id="income" className="scroll-mt-24">
      <CardHeader className="pb-4">
        <CardTitle className="text-[32px]">
          <span className="brand-text">Income</span>
        </CardTitle>
        <p className="max-w-prose text-sm text-muted-foreground">
          Your next payday sets the "until" date for Safe to Spend.
        </p>
      </CardHeader>
      <CardContent className="space-y-6">
        <ul className="ledger">
          {incomes?.map((i: Income) => (
            <li key={i.income_id} className="ledger-row">
              <div className="flex min-w-0 items-center gap-3">
                <span
                  aria-hidden
                  className="h-9 w-1.5 shrink-0 rounded-full bg-mint"
                />
                <div className="min-w-0">
                <p className="truncate text-[15px] font-medium" title={i.label}>
                  {i.label}
                </p>
                <p className="text-[13px] leading-snug text-muted-foreground">
                  {formatINR(i.amount_paise)} on the {ordinal(i.day_of_month)},
                  into {accountName(accounts, i.account_id)}
                </p>
                </div>
              </div>
              <Button
                variant="ghost"
                size="icon"
                className="h-9 w-9 shrink-0"
                aria-label={`Remove ${i.label}`}
                onClick={() =>
                  window.confirm(`Remove "${i.label}"?`) &&
                  remove.mutate(i.income_id)
                }
              >
                <Trash2 className="h-4 w-4" />
              </Button>
            </li>
          ))}
        </ul>
        {incomes?.length === 0 && (
          <p className="empty-note">No income yet. Add your salary below.</p>
        )}
        <form
          onSubmit={submit}
          className="form-grid border-t border-border pt-6"
          noValidate
        >
          <div className="field">
            <Label htmlFor="inc-label">Name</Label>
            <Input
              id="inc-label"
              value={f.label}
              onChange={(e) => setF({ ...f, label: e.target.value })}
              placeholder="Salary"
            />
          </div>
          <div className="field">
            <Label htmlFor="inc-amount">Amount</Label>
            <MoneyInput
              id="inc-amount"
              value={f.amount}
              onChange={(e) => setF({ ...f, amount: e.target.value })}
            />
          </div>
          <div className="field">
            <Label htmlFor="inc-day">Day of month</Label>
            <Input
              id="inc-day"
              inputMode="numeric"
              maxLength={2}
              value={f.day}
              onChange={(e) => setF({ ...f, day: e.target.value })}
              placeholder="30"
            />
          </div>
          <div className="field">
            <Label htmlFor="inc-account">Credited to</Label>
            <AccountSelect
              id="inc-account"
              accounts={accounts}
              value={f.account}
              onChange={(v) => setF({ ...f, account: v })}
            />
          </div>
          {error && (
            <p role="alert" className="col-span-full text-sm text-destructive">
              {error}
            </p>
          )}
          <div className="form-actions">
            <ResetButton
              label="Clear"
              onReset={() => {
                setF({ label: "", amount: "", day: "", account: "" });
                setError(null);
              }}
            />
            <Button type="submit" disabled={create.isPending}>
              Add income
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}

// ---------- settings ----------

export function SettingsSection() {
  const { data } = useSettings();
  const { data: summary } = useSummary();
  const [spending, setSpending] = useState("");
  const [allocDay, setAllocDay] = useState("10");
  const [floor, setFloor] = useState("");
  const [months, setMonths] = useState("3");
  const [autoPost, setAutoPost] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const save = usePlannerMutation(planApi.updateSettings, [keys.settings], {
    success: "Saved",
  });

  const resetDefaults = useResetSettings();

  // Fill the form from the settings each time they arrive. Done during render rather than in an effect.
  const [seenData, setSeenData] = useState<typeof data>(undefined);
  const fillFrom = (d: NonNullable<typeof data>) => {
    setError(null);
    setSpending(
      d.spending_bps != null
        ? formatPercent(d.spending_bps)
        : d.spending_paise == null
          ? ""
          : paiseToInput(d.spending_paise),
    );
    setAllocDay(String(d.allocation_day));
    setFloor(
      d.savings_floor_paise == null ? "" : paiseToInput(d.savings_floor_paise),
    );
    setMonths(String(d.recovery_months));
    setAutoPost(d.auto_post);
  };
  if (data !== seenData) {
    setSeenData(data);
    if (data) {
      setSpending(
        data.spending_bps != null
          ? formatPercent(data.spending_bps)
          : data.spending_paise == null
            ? ""
            : paiseToInput(data.spending_paise),
      );
      setAllocDay(String(data.allocation_day));
      setFloor(
        data.savings_floor_paise == null
          ? ""
          : paiseToInput(data.savings_floor_paise),
      );
      setMonths(String(data.recovery_months));
      setAutoPost(data.auto_post);
    }
  }

  const income = summary?.budget.income_paise ?? 0;
  const spendParsed = parseAmountOrPercent(spending);
  // what the spending box works out to in rupees a month (a percentage follows your income)
  const spendPaise =
    spendParsed.kind === "amount"
      ? spendParsed.paise
      : spendParsed.kind === "percent"
        ? Math.floor((income * spendParsed.bps) / 10_000)
        : spendParsed.kind === "empty"
          ? Math.floor((income * 20) / 100)
          : null;
  const rest =
    income > 0 && summary && spendPaise !== null
      ? income - summary.budget.needs_paise - spendPaise
      : null;

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const fl = floor.trim() ? toPaise(floor) : null;
    const day = parseDay(allocDay);
    const m = Number(months);
    if (spendParsed.kind === "invalid") {
      return setError(
        "Spending must be an amount like 18875 or a percentage like 25%.",
      );
    }
    if (floor.trim() && (fl === null || fl < 0)) {
      return setError("The floor must be zero or more.");
    }
    if (day === null || !Number.isInteger(m) || m < 1 || m > 24) {
      return setError(
        "Allocation day must be 1-31 and months between 1 and 24.",
      );
    }
    if (!data) return;
    setError(null);
    save.mutate({
      ...data,
      spending_paise: spendParsed.kind === "amount" ? spendParsed.paise : null,
      spending_bps: spendParsed.kind === "percent" ? spendParsed.bps : null,
      allocation_day: day,
      savings_floor_paise: fl,
      recovery_months: m,
      auto_post: autoPost,
    });
  };

  return (
    <Card>
      <CardHeader className="pb-4">
        <CardTitle className="text-[32px]">
          <span className="brand-text">Budget</span>
        </CardTitle>
        <p className="max-w-prose text-sm text-muted-foreground">
          Needs are your listed bills. You set how much to spend each month;
          everything left over is savings.
        </p>
      </CardHeader>
      <CardContent>
        <form onSubmit={submit} className="form-grid" noValidate>
          <div className="field">
            <div className="flex items-center gap-1.5">
              <Label htmlFor="spending">Spending per month</Label>
              <InfoTip text="Food, other travel and fun: the pot you can swipe against. Type an amount (18875) or a percentage of your income (25%). Empty = 20% of your income." />
            </div>
            <Input
              id="spending"
              inputMode="decimal"
              value={spending}
              onChange={(e) => setSpending(e.target.value)}
              placeholder="18875 or 25%"
              aria-invalid={spendParsed.kind === "invalid"}
            />
            {spendParsed.kind === "invalid" && (
              <p className="text-xs leading-snug text-destructive">
                Use an amount like 18875 or a percentage like 25%.
              </p>
            )}
            {spendParsed.kind === "percent" &&
              spendPaise !== null &&
              income > 0 && (
                <p className="text-xs leading-snug text-muted-foreground">
                  {formatPercent(spendParsed.bps)} of {formatINR(income)} ={" "}
                  {formatINR(spendPaise)} a month, and it follows your income.
                </p>
              )}
            {rest !== null && (
              <p className="text-xs leading-snug text-muted-foreground">
                That leaves {formatINR(rest)} a month for savings.
              </p>
            )}
          </div>
          <div className="field">
            <div className="flex items-center gap-1.5">
              <Label htmlFor="alloc-day">Savings move by day</Label>
              <InfoTip text="The day of the month your needs money and the rest of your savings should have moved to the reserve account." />
            </div>
            <Input
              id="alloc-day"
              inputMode="numeric"
              maxLength={2}
              value={allocDay}
              onChange={(e) => setAllocDay(e.target.value)}
            />
          </div>
          <div className="field col-span-full">
            <div className="flex items-center gap-1.5">
              <Label htmlFor="floor">Savings floor in the reserve</Label>
              <InfoTip text="Savings in the reserve account that card bills must never eat. You'll be warned if it drops below this." />
            </div>
            <div className="flex flex-wrap gap-2">
              <div className="min-w-0 flex-1 basis-28">
                <MoneyInput
                  id="floor"
                  value={floor}
                  onChange={(e) => setFloor(e.target.value)}
                  placeholder="No floor"
                />
              </div>
              {summary && summary.pots.reserve.account_name && (
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  className="h-10 shrink-0"
                  onClick={() =>
                    setFloor(
                      paiseToInput(
                        Math.max(0, summary.pots.reserve.free_savings_paise),
                      ),
                    )
                  }
                >
                  Use today's free savings
                </Button>
              )}
            </div>
          </div>
          <div className="field col-span-full">
            <div className="flex items-center gap-1.5">
              <Label htmlFor="months">
                Pay an overspend back over (months)
              </Label>
              <InfoTip text="If you spend more than planned, the working page shows how much to rebuild each month for this many months so no FD is touched." />
            </div>
            <Input
              id="months"
              inputMode="numeric"
              maxLength={2}
              value={months}
              onChange={(e) => setMonths(e.target.value)}
            />
          </div>
          <label className="col-span-full flex items-start gap-3 text-sm">
            <input
              id="auto-post"
              type="checkbox"
              className="mt-0.5 h-4 w-4 accent-brand"
              checked={autoPost}
              onChange={(e) => setAutoPost(e.target.checked)}
            />
            <span className="field">
              <span className="font-medium">
                Update balances automatically on payday and bill dates
              </span>
              <span className="text-xs leading-snug text-muted-foreground">
                Salary is added and fixed payments are taken off your account
                balances on their dates. You only re-type a balance when it
                drifts.
              </span>
            </span>
          </label>
          {error && (
            <p role="alert" className="col-span-full text-sm text-destructive">
              {error}
            </p>
          )}
          <div className="form-actions">
            <ResetButton
              label="Undo my edits"
              disabled={!data}
              onReset={() => data && fillFrom(data)}
            />
            <ResetButton
              label="Reset to defaults"
              disabled={resetDefaults.isPending}
              confirm="Put the budget settings back to their defaults? Your saved spending, savings floor and other choices here will be cleared."
              onReset={() => resetDefaults.mutate()}
            />
            <Button type="submit" disabled={save.isPending || !data}>
              Save budget
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}

const SECTIONS = [
  { id: "month", label: "This month" },
  { id: "afford", label: "Can I afford it?" },
  { id: "bills", label: "Bills" },
  { id: "goals", label: "Goals" },
  { id: "income", label: "Income" },
  { id: "fixed", label: "Fixed payments" },
] as const;
type SectionId = (typeof SECTIONS)[number]["id"];
const isSection = (v: string): v is SectionId =>
  SECTIONS.some((s) => s.id === v);

/**
 * The Budget page used to stack six forms into one 4,500px scroll. Now one section shows at a time,
 * picked from a bar that sticks to the top. The section lives in the URL hash, so /plan#afford, back
 * and refresh all still land where you were.
 */
export default function PlanPage() {
  const { data: accounts = [] } = useAccounts();
  const { data: incomes } = useIncomes();
  const { data: commitments } = useCommitments();
  const { hash } = useLocation();
  const navigate = useNavigate();
  const wanted = decodeURIComponent(hash.slice(1));
  const active: SectionId = isSection(wanted) ? wanted : "month";

  const counts: Partial<Record<SectionId, number>> = {
    income: incomes?.length,
    fixed: commitments?.length,
  };
  const pick = (id: SectionId) => {
    window.scrollTo?.({ top: 0 });
    navigate(
      { hash: id === "month" ? "" : `#${id}` },
      { replace: true, viewTransition: true },
    );
  };

  // The page's one action sits in its header: a goal on Goals, a fixed payment on Bills.
  const [addingGoal, setAddingGoal] = useState(false);
  const [addingPayment, setAddingPayment] = useState(false);
  const action =
    active === "goals"
      ? { label: "Add a goal", onClick: () => setAddingGoal(true) }
      : active === "bills"
        ? { label: "Add fixed payment", onClick: () => setAddingPayment(true) }
        : null;
  // Bills, goals and fixed payments use the full width; the forms read better narrow.
  const wide = active === "bills" || active === "goals" || active === "fixed";

  return (
    <div className="min-h-screen text-foreground">
      <Header />
      <PageMain className="page flex flex-col gap-5 md:gap-7">
        <section aria-label="Budget" className="flex flex-col gap-5">
          <div className="flex items-start justify-between gap-3 md:items-end md:gap-4">
            <div className="min-w-0">
              <h1 className="m-0 text-balance text-section-title text-foreground md:text-hero-title">Budget</h1>
              <p className="m-0 mt-1 text-body-sm text-muted-foreground md:text-body-md">
                This month's plan: what to set aside, what's due, and what you can afford.
              </p>
            </div>
            {action && (
              <button
                type="button"
                onClick={action.onClick}
                className="inline-flex min-h-9 shrink-0 items-center gap-1.5 rounded-input bg-primary px-3 text-label-sm text-primary-foreground transition-opacity duration-180 ease-state hover:opacity-90 md:gap-2 md:px-4"
              >
                <Plus className="h-4 w-4" aria-hidden />
                {action.label}
              </button>
            )}
          </div>

          <nav aria-label="Budget sections" className={segBarClass}>
            <ScrollFade watch={active} className={segRowClass}>
            {SECTIONS.map((s) => {
              const on = s.id === active;
              const n = counts[s.id];
              return (
                <button
                  key={s.id}
                  type="button"
                  aria-current={on ? "true" : undefined}
                  onClick={() => pick(s.id)}
                  className={segItemClass(on)}
                >
                  {s.label}
                  {n ? <span className="ml-1 font-mono tabular-nums">{n}</span> : null}
                </button>
              );
            })}
            </ScrollFade>
          </nav>
        </section>

        <div className={cn("flex flex-col gap-4 md:gap-6", !wide && "max-w-3xl")}>
          {active === "month" && <GuidanceCard />}
          {active === "afford" && <AffordPanel />}
          {active === "bills" && <BillsPanel />}
          {active === "goals" && <GoalsPanel adding={addingGoal} onAdding={setAddingGoal} />}
          {active === "income" && <IncomeSection accounts={accounts} />}
          {active === "fixed" && <FixedPayments accounts={accounts} />}
        </div>
        <footer className="border-t border-separator pt-3 text-body-sm text-muted-foreground">
          Pay day, buffers and how the pots split are in{" "}
          <Link
            to="/account"
            className="inline-flex min-h-10 items-center text-foreground underline underline-offset-4 transition-colors duration-180 ease-state hover:text-accent-blue md:min-h-0"
          >
            Settings › Budget settings
          </Link>
          .
        </footer>
        {addingPayment && <AddPaymentDialog accounts={accounts} onClose={() => setAddingPayment(false)} />}
      </PageMain>
    </div>
  );
}
