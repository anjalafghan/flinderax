import { Link } from "react-router-dom";

import type { Bill, BillSuggestion, SinkingFund } from "@/services/types";
import {
  monthName,
  useAddSuggestion,
  useBills,
  useBillSuggestions,
  useDismissSuggestion,
  usePutOff,
  useRestoreSuggestions,
} from "@/hooks/usePlanner";
import { ResetButton } from "@/components/ui/reset-button";
import { Bar, Kpi, Panel } from "@/components/ui/panel";
import { defaultBucket } from "@/utils/buckets";
import { formatDay } from "@/utils/dates";
import { formatINR } from "@/utils/money";
import { cn } from "@/utils/cn";
import {
  coveredLine,
  daysBetween,
  groupBillsByWeek,
  localIsoDate,
  nextBills,
  progressPercent,
} from "@/utils/planner";

const KIND_LABEL: Record<Bill["kind"], string> = {
  monthly: "Monthly",
  yearly: "Yearly",
  periodic: "Every few months",
  card_bill: "Card bill",
  date: "Date",
};

/** How close a bill is, as a colour: today or tomorrow is red, this week amber, later calm blue. */
function urgency(days: number): { tile: string; dot: string; text: string } {
  if (days <= 1)
    return {
      tile: "border-accent-red/40 bg-accent-red/15 text-accent-red",
      dot: "bg-accent-red",
      text: "text-accent-red",
    };
  if (days <= 7)
    return {
      tile: "border-accent-amber/40 bg-accent-amber/15 text-accent-amber",
      dot: "bg-accent-amber",
      text: "text-accent-amber",
    };
  return {
    tile: "border-accent-blue/35 bg-accent-blue/15 text-accent-blue",
    dot: "bg-accent-blue",
    text: "text-muted-foreground",
  };
}

/** The small tag under a bill's name. */
const tagClass =
  "inline-block rounded-sm border border-separator bg-raised px-2 py-0.5 text-body-sm text-accent-blue";

const countLabel = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

function BillRow({ bill }: { bill: Bill }) {
  const tone = urgency(daysBetween(localIsoDate(), bill.date));
  const covered = coveredLine(bill, formatINR);
  const [day, mon] = formatDay(bill.date).split(" ");
  const putOff = usePutOff();
  // Only a payment every few months (a perfume, clothes) can wait a month.
  const canPutOff = bill.kind === "periodic" && bill.commitment_id !== null;
  return (
    <li className="flex items-center justify-between gap-3 px-3 py-3 md:gap-4 md:px-4">
      <div className="flex min-w-0 items-center gap-3 md:gap-3.5">
        <span
          className={cn(
            "flex h-11 w-11 shrink-0 flex-col items-center justify-center rounded-sm border",
            tone.tile,
          )}
        >
          <span className="font-metric text-metric-md leading-none tabular-nums">{day}</span>
          <span className="mt-0.5 font-mono text-[10px] uppercase leading-tight opacity-90">{mon}</span>
        </span>
        <div className="min-w-0">
          <p className="m-0 truncate text-body-md font-medium text-foreground" title={bill.label}>
            {bill.label}
          </p>
          <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className={tagClass}>{KIND_LABEL[bill.kind]}</span>
            {canPutOff && (
              <button
                type="button"
                className="text-body-sm text-muted-foreground underline-offset-4 transition-colors duration-180 ease-state hover:text-foreground hover:underline disabled:opacity-60"
                aria-label={`Not in ${monthName(bill.date.slice(0, 7))}: put ${bill.label} off a month`}
                disabled={putOff.isPending}
                onClick={() =>
                  putOff.mutate({ id: bill.commitment_id!, label: bill.label })
                }
              >
                Not in {monthName(bill.date.slice(0, 7))}
              </button>
            )}
          </div>
          {covered && <p className="m-0 mt-1 text-body-sm text-muted-foreground">{covered}</p>}
        </div>
      </div>
      <span className="shrink-0 font-metric text-card-title tabular-nums text-foreground md:text-section-title">
        {formatINR(bill.amount_paise)}
      </span>
    </li>
  );
}

function SuggestionRow({ s }: { s: BillSuggestion }) {
  const add = useAddSuggestion();
  const dismiss = useDismissSuggestion();
  const every = s.every === "yearly" ? "every year" : "every month";
  const addIt = () =>
    add.mutate({
      label: s.label,
      amount_paise: s.amount_paise,
      day_of_month: s.day,
      account_id: null,
      to_account_id: null,
      category: "subscription",
      bucket: defaultBucket("subscription"),
      frequency: s.every,
      due_month: s.every === "yearly" ? s.month : null,
      every_months: 1,
      first_month: null,
      active: true,
      start_month: null,
      end_month: null,
    });
  return (
    <li className="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5">
      <div className="flex min-w-0 items-center gap-3">
        <span aria-hidden className="h-2 w-2 shrink-0 rounded-pill bg-accent-blue" />
        <div className="min-w-0">
          <p className="m-0 truncate text-body-md font-medium text-foreground">{s.merchant}</p>
          <p className="m-0 mt-0.5 text-body-sm text-muted-foreground">
            Looks like a subscription:{" "}
            <span className="font-metric tabular-nums text-foreground">{formatINR(s.amount_paise)}</span> {every}
            {s.was_paise !== null && (
              <span className="text-accent-amber"> · went up from {formatINR(s.was_paise)}</span>
            )}
          </p>
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-2 max-sm:w-full max-sm:pl-5">
        <button
          type="button"
          onClick={addIt}
          disabled={add.isPending || dismiss.isPending}
          className="min-h-8 rounded-input bg-primary px-3.5 text-body-sm font-semibold text-primary-foreground transition-opacity duration-180 ease-state hover:opacity-90 disabled:opacity-60"
        >
          Add
        </button>
        <button
          type="button"
          onClick={() => dismiss.mutate(s.merchant)}
          disabled={add.isPending || dismiss.isPending}
          className="min-h-8 rounded-input border border-separator bg-raised px-3 text-body-sm text-muted-foreground transition-colors duration-180 ease-state hover:text-foreground disabled:opacity-60"
        >
          Not a subscription
        </button>
      </div>
    </li>
  );
}

function SinkingFundRow({ f }: { f: SinkingFund }) {
  const pct = progressPercent(f.saved_paise, f.amount_paise);
  return (
    <li className="flex min-w-0 flex-col gap-2 rounded-input border border-separator bg-canvas p-3 md:p-3.5">
      <div className="flex items-baseline justify-between gap-2">
        <span className="min-w-0 truncate text-body-md font-medium text-foreground" title={f.label}>
          {f.label}
        </span>
        <span className="shrink-0 font-metric text-body-md tabular-nums text-foreground">
          {formatINR(f.amount_paise)}
        </span>
      </div>
      <div
        role="progressbar"
        aria-label={`${f.label} saved`}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={pct}
      >
        <Bar pct={pct} accent="emerald" />
      </div>
      <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5 text-body-sm text-muted-foreground">
        <span>{formatINR(f.saved_paise)} set aside</span>
        <span className="font-mono">
          Due {formatDay(f.due)}
          <span className="max-md:hidden"> · {pct}%</span>
        </span>
      </div>
    </li>
  );
}

const cardHead = (id: string, title: string, note: string, badge?: string) => (
  <div className="flex items-center justify-between gap-4">
    <div>
      <h3 id={id} className="m-0 text-section-title text-foreground">
        {title}
      </h3>
      <p className="m-0 mt-0.5 text-body-sm text-muted-foreground">{note}</p>
    </div>
    {badge && (
      <span className="shrink-0 rounded-sm border border-separator bg-canvas px-2.5 py-1 font-mono text-body-sm tabular-nums text-muted-foreground">
        {badge}
      </span>
    )}
  </div>
);

/** Budget › Bills: every bill in the next 30 days by week, possible subscriptions, and what is being saved up for. */
export function BillsPanel() {
  const { data, isLoading, isError } = useBills(30);
  const { data: suggestions = [] } = useBillSuggestions();
  const restoreDismissed = useRestoreSuggestions();
  const today = localIsoDate();
  const weeks = data ? groupBillsByWeek(data.bills, today) : [];
  const sum = (xs: { amount_paise: number }[]) => xs.reduce((a, b) => a + b.amount_paise, 0);
  const thisWeek = data ? data.bills.filter((b) => daysBetween(today, b.date) <= 7) : [];
  const funds = data?.sinking_funds ?? [];
  const fundsTarget = sum(funds);
  const fundsSaved = funds.reduce((a, f) => a + f.saved_paise, 0);

  return (
    <div id="bills" className="flex scroll-mt-24 flex-col gap-4 md:gap-6">
      {isLoading && <p className="m-0 text-body-sm text-muted-foreground">Loading bills...</p>}
      {isError && <p className="m-0 text-body-sm text-destructive">Could not load bills. Try again in a moment.</p>}

      {data && (
        <section aria-label="Bills summary" className="grid grid-cols-2 items-stretch gap-3 md:grid-cols-3 md:gap-4">
          <Kpi
            label="Due in next 30 days"
            dot="amber"
            value={formatINR(data.total_paise)}
            note={`${countLabel(data.bills.length, "bill")} across ${countLabel(weeks.length, "week")}`}
          />
          <Kpi
            label="Due this week"
            dot="blue"
            value={formatINR(sum(thisWeek))}
            note={
              thisWeek.length > 0
                ? `${thisWeek[0].label} on ${formatDay(thisWeek[0].date)}${thisWeek.length > 1 ? ` and ${thisWeek.length - 1} more` : ""}`
                : "Nothing due this week"
            }
          />
          <Kpi
            className="max-md:col-span-2"
            label="Saving up for"
            dot="muted"
            value={formatINR(fundsTarget)}
            note={`${countLabel(funds.length, "irregular bill")} · ${formatINR(fundsSaved)} set aside`}
          />
        </section>
      )}

      <div className="grid grid-cols-1 items-start gap-4 md:gap-6 lg:grid-cols-12">
        <div className="flex flex-col gap-4 md:gap-6 lg:col-span-7">
          <Panel aria-labelledby="upcoming-bills-title" className="flex flex-col gap-5 md:gap-6">
            {cardHead(
              "upcoming-bills-title",
              "Upcoming bills",
              "Grouped by due week in the next 30 days",
              data ? countLabel(data.bills.length, "bill") : undefined,
            )}
            {data && weeks.length === 0 && (
              <p className="m-0 text-body-sm text-muted-foreground">Nothing due in the next 30 days.</p>
            )}
            {weeks.map((w) => (
              <section key={w.key} aria-label={w.label} className="flex flex-col gap-2.5">
                <div className="flex items-center justify-between">
                  <h4 className="m-0 font-sans text-label-sm text-muted-foreground">{w.label}</h4>
                  <span className="font-mono text-body-sm tabular-nums text-muted-foreground">
                    {formatINR(sum(w.bills))}
                  </span>
                </div>
                <ul className="m-0 list-none divide-y divide-separator overflow-hidden rounded-input border border-separator bg-canvas p-0">
                  {w.bills.map((b) => (
                    <BillRow key={`${b.date}-${b.label}-${b.kind}`} bill={b} />
                  ))}
                </ul>
              </section>
            ))}
          </Panel>

          <Panel aria-labelledby="subscriptions-title" className="flex flex-col gap-4">
            {cardHead(
              "subscriptions-title",
              "Possible subscriptions",
              "Repeating payments spotted in your statements",
              `${suggestions.length} spotted`,
            )}
            {suggestions.length > 0 ? (
              <ul
                aria-label="Subscription suggestions"
                className="m-0 list-none divide-y divide-separator overflow-hidden rounded-input border border-separator bg-canvas p-0"
              >
                {suggestions.map((s) => (
                  <SuggestionRow key={s.merchant} s={s} />
                ))}
              </ul>
            ) : (
              <p className="m-0 text-body-sm text-muted-foreground">Nothing new spotted.</p>
            )}
            <div>
              <ResetButton
                label="Bring back dismissed suggestions"
                disabled={restoreDismissed.isPending}
                onReset={() => restoreDismissed.mutate()}
              />
            </div>
          </Panel>
        </div>

        {data && funds.length > 0 && (
          <Panel as="div" aria-labelledby="saving-up-title" className="flex flex-col gap-4 lg:col-span-5">
            {cardHead(
              "saving-up-title",
              "Saving up for",
              "Set aside monthly for irregular bills",
              `${progressPercent(fundsSaved, fundsTarget)}%`,
            )}
            <ul className="m-0 grid list-none grid-cols-1 gap-2.5 p-0 min-[400px]:grid-cols-2 lg:grid-cols-1">
              {funds.map((f) => (
                <SinkingFundRow key={`${f.label}-${f.due}`} f={f} />
              ))}
            </ul>
          </Panel>
        )}
      </div>
    </div>
  );
}

/** "in 2 days" / "today" / "tomorrow". */
function inDays(n: number): string {
  if (n <= 0) return "today";
  if (n === 1) return "tomorrow";
  return `in ${n} days`;
}

/** Home-screen ledger: the next week's bills, one hairline row each, then the total. */
export function DueSoonCard() {
  const { data } = useBills(30);
  const today = localIsoDate();
  const soon = data ? nextBills(data.bills, today, 7, 5) : [];
  if (soon.length === 0) return null;
  const total = soon.reduce((a, b) => a + b.amount_paise, 0);
  return (
    <section aria-labelledby="due-title" className="flex w-full flex-col">
      <div className="flex items-baseline justify-between gap-4 pb-3.5">
        <h2
          id="due-title"
          className="m-0 title-2"
        >
          Due soon
        </h2>
        <Link
          to="/plan#bills"
          className="inline-flex min-h-11 items-center text-sm font-medium text-foreground"
        >
          All bills
        </Link>
      </div>
      <ul className="m-0 list-none p-0">
        {soon.map((b) => {
          const covered = coveredLine(b, formatINR);
          const daysAway = daysBetween(today, b.date);
          const tone = urgency(daysAway);
          return (
            <li
              key={`${b.date}-${b.label}-${b.kind}`}
              className="flex items-center gap-5 border-t border-border py-[18px]"
            >
              <span className="flex w-16 shrink-0 items-center gap-2 text-sm text-muted-foreground">
                <span
                  aria-hidden
                  className={cn("h-2.5 w-2.5 shrink-0 rounded-full", tone.dot)}
                />
                {formatDay(b.date)}
              </span>
              <span className="flex min-w-0 flex-auto flex-col gap-0.5">
                <span className="truncate text-base font-medium">
                  {b.label}
                </span>
                <span className="text-[13px] text-muted-foreground">
                  {KIND_LABEL[b.kind]} ·{" "}
                  <span className={cn("font-medium", tone.text)}>
                    {inDays(daysAway)}
                  </span>
                  {covered && <> · {covered}</>}
                </span>
              </span>
              <span className="shrink-0 font-display text-2xl">
                {formatINR(b.amount_paise)}
              </span>
            </li>
          );
        })}
      </ul>
      <div className="flex items-center justify-between gap-5 border-t border-foreground pt-[18px]">
        <span className="text-sm text-muted-foreground">Total this week</span>
        <span className="font-display text-2xl">{formatINR(total)}</span>
      </div>
    </section>
  );
}
