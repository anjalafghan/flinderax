import { useEffect, useState } from "react";
import { CalendarClock, ChevronDown, Plus, Trash2, X } from "lucide-react";

import { planApi } from "@/services/api";
import type { Account, Bucket, Commitment } from "@/services/types";
import { keys, useCommitments, usePlannerMutation } from "@/hooks/usePlanner";
import { AccountSelect } from "@/components/feature/AccountSelect";
import { Button } from "@/components/ui/button";
import { ChipGroup } from "@/components/ui/chips";
import { InfoTip } from "@/components/ui/info-tip";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { ResetButton } from "@/components/ui/reset-button";
import { Select } from "@/components/ui/select";
import { Stepper } from "@/components/ui/stepper";
import { Figure } from "@/components/feature/glance/parts";
import { formatINR, toPaise } from "@/utils/money";
import {
  addMonths,
  firstBuyMonth,
  formatYearMonth,
  MONTHS,
  ordinal,
  thisYearMonth,
} from "@/utils/dates";
import { accountName } from "@/utils/planner";
import { checkDatedAmount } from "@/utils/validate";
import { BUCKET_HELP, BUCKET_LABEL, defaultBucket } from "@/utils/buckets";
import { cn } from "@/utils/cn";
import { freqOf } from "@/utils/freq";
import {
  byDay,
  cadenceOf,
  dueMonthMissing,
  matches,
  monthlyShare,
  runsIn,
  overview,
  type Filter,
} from "./fixed";

// Fixed-payment categories, most used first: drawn from what this household actually pays on a
// fixed day (EMIs, house, phone and internet, office travel, the car, insurance, fees like the CA).
// Each lands in a bucket by default (`defaultBucket`), which the user can change.
const CATEGORIES = [
  "bills",
  "emi",
  "house",
  "rent",
  "family",
  "phone",
  "internet",
  "transport",
  "car",
  "insurance",
  "health",
  "gym",
  "fees",
  "sip",
  "rd",
  "investment",
  "subscription",
  "entertainment",
  "shopping",
  "dates",
  "gifts",
  "travel",
  "donation",
  "other",
];
/** Abbreviations the chips would otherwise show as "Emi", "Sip", "Rd". */
const CATEGORY_LABEL: Record<string, string> = {
  emi: "EMI",
  sip: "SIP",
  rd: "RD",
};
const BUCKETS: Bucket[] = ["needs", "savings", "wants"];

/** Needs sky, spending coral, savings mint, as in the monthly split elsewhere. */
const BUCKET_COLOR: Record<Bucket, string> = {
  needs: "hsl(var(--c-sky))",
  wants: "hsl(var(--c-coral))",
  savings: "hsl(var(--c-mint))",
};
/** The overview bar's order: what's put away first, then needs, then spending. */
const BAR_ORDER: Bucket[] = ["savings", "needs", "wants"];

const plural = (n: number, one: string, many = `${one}s`) =>
  `${n} ${n === 1 ? one : many}`;

// ---------- a row ----------

/** "Every month", "₹24,000 yearly in Aug", "₹4,000 every 4 months from May 2027". */
function cadenceText(c: Commitment): string {
  const f = freqOf(c);
  if (f.kind === "yearly") {
    return `${formatINR(c.amount_paise)} yearly${c.due_month ? ` in ${MONTHS[c.due_month - 1]}` : ""}`;
  }
  if (f.kind === "every") {
    return `${formatINR(c.amount_paise)} every ${f.months} months from ${formatYearMonth(f.first)}`;
  }
  return "Every month";
}

/** The bucket a payment counts toward, as a pill that is also the control for changing it. */
function BucketPill({
  c,
  onChange,
  disabled,
}: {
  c: Commitment;
  onChange: (b: Bucket) => void;
  disabled: boolean;
}) {
  const color = BUCKET_COLOR[c.bucket];
  return (
    <select
      aria-label={`Counts toward, for ${c.label}`}
      value={c.bucket}
      disabled={disabled}
      onChange={(e) => onChange(e.target.value as Bucket)}
      className="h-7 cursor-pointer appearance-none rounded-full border-0 px-3 text-center text-[12px] font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
      style={{
        color,
        background: `color-mix(in srgb, ${color} 15%, transparent)`,
      }}
    >
      {BUCKETS.map((b) => (
        <option key={b} value={b}>
          {BUCKET_LABEL[b]}
        </option>
      ))}
    </select>
  );
}

function CommitmentRow({
  c,
  accounts,
}: {
  c: Commitment;
  accounts: Account[];
}) {
  const refresh = [keys.commitments, keys.bills];
  const update = usePlannerMutation(planApi.updateCommitment, refresh);
  const remove = usePlannerMutation(planApi.removeCommitment, refresh, {
    success: "Removed",
  });
  const freq = freqOf(c);
  const everyFew = freq.kind === "every";
  // Its first one comes sooner than a full round of saving: offer to start saving now instead.
  const now = thisYearMonth();
  const tooSoon =
    everyFew &&
    c.active &&
    !!c.first_month &&
    c.first_month >= now &&
    c.first_month < addMonths(now, c.every_months);
  const [picking, setPicking] = useState(tooSoon);
  return (
    <li
      className={cn(
        "flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3 transition-opacity",
        !runsIn(c, now) && "opacity-55",
      )}
    >
      <div className="flex min-w-0 flex-1 items-center gap-3.5">
        <span
          aria-label={`On the ${ordinal(c.day_of_month)}`}
          className="grid h-10 w-10 shrink-0 place-items-center rounded-xl bg-fill text-[13px] font-semibold tabular-nums"
        >
          {ordinal(c.day_of_month)}
        </span>
        <div className="min-w-0">
          <p className="flex flex-wrap items-center gap-2 text-[15px] font-medium">
            <span className="truncate" title={c.label}>
              {c.label}
            </span>
            {dueMonthMissing(c) && (
              <span className="tone-warn rounded-full px-2 py-0.5 text-[11px] font-semibold">
                Due month not set
              </span>
            )}
            {!c.active && (
              <span className="tone-quiet rounded-full px-2 py-0.5 text-[11px] font-semibold">
                Paused
              </span>
            )}
            {c.active && c.end_month && now > c.end_month && (
              <span className="tone-quiet rounded-full px-2 py-0.5 text-[11px] font-semibold">
                Ended
              </span>
            )}
            {c.active && c.start_month && now < c.start_month && (
              <span className="tone-quiet rounded-full px-2 py-0.5 text-[11px] font-semibold">
                {`Starts ${formatYearMonth(c.start_month)}`}
              </span>
            )}
          </p>
          <p className="footnote">
            {accountName(accounts, c.account_id)}
            {c.to_account_id && ` → ${accountName(accounts, c.to_account_id)}`}{" "}
            · {cadenceText(c)}
            {c.start_month && ` · saving from ${formatYearMonth(c.start_month)}`}
            {c.end_month && ` · until ${formatYearMonth(c.end_month)}`}
            {c.spread && ` · paid through the month by ${catLabel(c.category).toLowerCase()} spends`}
          </p>
        </div>
      </div>
      <div className="ml-auto flex shrink-0 items-center gap-2">
        <BucketPill
          c={c}
          disabled={update.isPending}
          onChange={(b) => update.mutate({ ...c, bucket: b })}
        />
        {c.frequency === "monthly" && c.every_months === 1 && (
          <Button
            variant="outline"
            size="sm"
            aria-pressed={c.spread}
            title="Paid in small bits through the month (fares, daily autopays): spends of its category pay it down"
            onClick={() => update.mutate({ ...c, spread: !c.spread })}
            disabled={update.isPending}
            className={cn(c.spread && "bg-raised text-foreground")}
          >
            Through the month
          </Button>
        )}
        <span className="w-24 text-right text-[15px] font-medium tabular-nums">
          {formatINR(monthlyShare(c))}
          <span className="text-[12px] font-normal text-muted-foreground">/mo</span>
        </span>
        <Button
          variant="outline"
          size="sm"
          onClick={() => update.mutate({ ...c, active: !c.active })}
          disabled={update.isPending}
        >
          {c.active ? "Pause" : "Resume"}
        </Button>
        {c.active && (
          <Button
            variant="ghost"
            size="icon"
            className={cn("h-9 w-9", picking && "bg-brand-tint text-brand-ink")}
            aria-label={`Start saving for ${c.label} from a month`}
            title="Start saving from..."
            aria-expanded={picking}
            onClick={() => setPicking((v) => !v)}
          >
            <CalendarClock className="h-4 w-4" />
          </Button>
        )}
        <Button
          variant="ghost"
          size="icon"
          className="h-9 w-9 hover:bg-over-tint hover:text-over"
          aria-label={`Remove ${c.label}`}
          onClick={() =>
            window.confirm(`Remove "${c.label}"?`) &&
            remove.mutate(c.commitment_id)
          }
        >
          <Trash2 className="h-4 w-4" />
        </Button>
      </div>
      {c.active && picking && (
        <StartSaving
          c={c}
          onClose={() => setPicking(false)}
          pending={update.isPending}
          onSave={(month) =>
            update.mutate(
              everyFew
                ? { ...c, first_month: firstBuyMonth(month, c.every_months) }
                : { ...c, start_month: month || null },
            )
          }
        />
      )}
    </li>
  );
}

/**
 * "Start saving from" for any fixed payment, in Needs, Spending or Savings. For a payment every few
 * months it moves the first buy to a full round of saving after that month; for a monthly or yearly
 * one it is the payment's first month, so nothing is set aside or due before it. Opened from the
 * row's calendar button, and up front when a payment every few months comes before a full round
 * of saving could.
 */
function StartSaving({
  c,
  onClose,
  onSave,
  pending,
}: {
  c: Commitment;
  onClose: () => void;
  onSave: (month: string) => void;
  pending: boolean;
}) {
  const freq = freqOf(c);
  const everyFew = freq.kind === "every";
  const [from, setFrom] = useState(
    everyFew ? thisYearMonth() : (c.start_month ?? thisYearMonth()),
  );
  const month = from || thisYearMonth();
  const preview = everyFew
    ? `First buy in ${formatYearMonth(firstBuyMonth(month, c.every_months))}`
    : freq.kind === "yearly"
      ? `${formatINR(Math.floor(c.amount_paise / 12))} a month set aside from ${formatYearMonth(month)}`
      : `First payment in ${formatYearMonth(month)}`;
  return (
    <div className="flex w-full flex-wrap items-center gap-2 pl-[3.375rem] text-[13px]">
      <Label htmlFor={`save-from-${c.commitment_id}`}>Start saving from</Label>
      <Input
        id={`save-from-${c.commitment_id}`}
        type="month"
        className="h-9 w-auto"
        value={from}
        onChange={(e) => setFrom(e.target.value)}
      />
      <span className="text-muted-foreground">{preview}</span>
      <Button
        size="sm"
        disabled={pending || !from}
        onClick={() => {
          onSave(from);
          onClose();
        }}
      >
        Save
      </Button>
      {!everyFew && c.start_month && (
        <Button
          variant="ghost"
          size="sm"
          disabled={pending}
          onClick={() => {
            onSave("");
            onClose();
          }}
        >
          Start now
        </Button>
      )}
      <Button variant="ghost" size="sm" onClick={onClose}>
        Cancel
      </Button>
    </div>
  );
}

// ---------- adding one ----------

type CadenceChoice = "monthly" | "yearly" | "every";

interface EveryFewFields {
  saving: "start" | "saved";
  saveFrom: string;
  nextDue: string;
}

/** The first month a payment every few months falls due: after a full round of saving, or the month given. */
function everyFewFirstMonth(f: EveryFewFields, every: number): string | null {
  return f.saving === "start"
    ? firstBuyMonth(f.saveFrom || thisYearMonth(), every)
    : f.nextDue || null;
}

/** "₹1,000 a month from Dec 2026. First buy in Apr 2027, then every 4 months." */
function everyFewPreview(
  f: EveryFewFields,
  amount: number | null,
  every: number,
): string {
  const share = amount
    ? `${formatINR(Math.floor(amount / every))} a month`
    : "A share each month";
  const first = everyFewFirstMonth(f, every) ?? thisYearMonth();
  if (f.saving === "start") {
    return `${share} from ${formatYearMonth(f.saveFrom || thisYearMonth())}. First buy in ${formatYearMonth(first)}, then every ${every} months.`;
  }
  return `${share} is set aside. Next due in ${formatYearMonth(first)}, then every ${every} months.`;
}

const BLANK = {
  label: "",
  amount: "",
  day: "",
  account: "",
  to: "",
  category: "bills",
  bucket: "needs" as Bucket,
  cadence: "monthly" as CadenceChoice,
  dueMonth: "",
  every: 4,
  saving: "start" as "start" | "saved",
  saveFrom: "",
  nextDue: "",
  start: "",
  end: "",
};

/** The dialog's fields: bordered on the page colour, as in the mockup. */
const FIELD =
  "h-10 rounded-input border border-separator bg-canvas focus-visible:border-foreground focus-visible:shadow-none focus-visible:ring-2 focus-visible:ring-accent-blue";
/** The smaller fields inside "More". */
const SMALL_FIELD = cn(FIELD, "h-9 bg-card text-[15px] md:text-[13px]");

/** The category list, grouped as the select shows it. */
const CATEGORY_GROUPS: { label: string; cats: string[] }[] = [
  { label: "Essentials & Home", cats: CATEGORIES.slice(0, 13) },
  { label: "Savings & Investing", cats: ["sip", "rd", "investment"] },
  { label: "Lifestyle & Dates", cats: CATEGORIES.slice(16) },
];
/** One tap for the categories picked most. */
const COMMON = ["bills", "rent", "sip", "insurance", "subscription"];
const catLabel = (c: string) =>
  CATEGORY_LABEL[c] ?? c.charAt(0).toUpperCase() + c.slice(1);

/** One choice in the yearly due-month picker: inverted when picked. */
function MonthChip({
  on,
  onPick,
  className,
  children,
}: {
  on: boolean;
  onPick: () => void;
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={on}
      onClick={onPick}
      className={cn(
        "rounded-[6px] border font-mono text-body-sm transition-colors duration-180 ease-state max-md:min-h-9",
        on
          ? "border-foreground bg-foreground font-semibold text-background"
          : "border-separator bg-card text-muted-foreground hover:text-foreground",
        className,
      )}
    >
      {children}
    </button>
  );
}

export function AddPaymentDialog({
  accounts,
  onClose,
}: {
  accounts: Account[];
  onClose: () => void;
}) {
  const [f, setF] = useState(BLANK);
  const [error, setError] = useState<string | null>(null);
  const create = usePlannerMutation(
    planApi.createCommitment,
    [keys.commitments, keys.bills],
    { success: "Added" },
  );
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const yearly = f.cadence === "yearly";
  const every = f.cadence === "every" ? f.every : 1;
  const pickCategory = (c: string) =>
    setF({ ...f, category: c, bucket: defaultBucket(c) });

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const checked = checkDatedAmount(f);
    if (!checked.ok) return setError(checked.error);
    const firstMonth = every > 1 ? everyFewFirstMonth(f, every) : null;
    if (firstMonth && f.end && firstMonth > f.end) {
      return setError(
        "The first time it falls due is after the last month, so it would never fall due.",
      );
    }
    setError(null);
    create.mutate(
      {
        label: checked.label,
        amount_paise: checked.amount_paise,
        day_of_month: checked.day_of_month,
        account_id: f.account || null,
        to_account_id: f.to || null,
        category: f.category,
        bucket: f.bucket,
        frequency: yearly ? "yearly" : "monthly",
        due_month: yearly && f.dueMonth ? Number(f.dueMonth) : null,
        every_months: every,
        // Blank (already saved, no month given) means this month: the server fills it in.
        first_month: firstMonth,
        active: true,
        start_month: f.start || null,
        end_month: f.end || null,
        spread: false,
      },
      { onSuccess: onClose },
    );
  };

  return (
    <div
      className="fixed inset-0 z-[60] flex items-end justify-center bg-foreground/30 backdrop-blur-sm sm:items-center sm:p-6"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-fixed-title"
        className="surface-enter relative max-h-[92dvh] w-full max-w-[560px] overflow-y-auto rounded-t-card border border-separator bg-card sm:rounded-card"
      >
        <header className="flex items-start justify-between gap-4 border-b border-separator px-6 py-5">
          <div className="flex flex-col gap-1">
            <h2
              id="add-fixed-title"
              className="m-0 font-display text-page-title text-foreground"
            >
              Add fixed payment
            </h2>
            <p className="m-0 text-body-sm text-muted-foreground">
              Taken out of Safe to Spend before payday.
            </p>
          </div>
          <button
            type="button"
            aria-label="Close"
            onClick={onClose}
            className="grid h-8 w-8 shrink-0 place-items-center rounded-input border border-separator bg-raised text-muted-foreground transition-colors duration-180 ease-state hover:border-muted-foreground hover:text-foreground"
          >
            <X className="h-4 w-4" aria-hidden />
          </button>
        </header>

        <form onSubmit={submit} className="flex flex-col gap-5 p-6" noValidate>
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-12">
            <div className="field sm:col-span-7">
              <Label htmlFor="cm-label">Name</Label>
              <Input
                id="cm-label"
                autoFocus
                className={FIELD}
                value={f.label}
                onChange={(e) => setF({ ...f, label: e.target.value })}
                placeholder="e.g. Phone bill, House rent"
              />
            </div>
            <div className="field sm:col-span-5">
              <Label htmlFor="cm-amount">
                {yearly ? "Amount per year" : every > 1 ? "Amount each time" : "Amount"}
              </Label>
              <div className="relative">
                <span
                  aria-hidden
                  className="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 font-metric text-muted-foreground"
                >
                  ₹
                </span>
                <MoneyInput
                  id="cm-amount"
                  className={cn(FIELD, "pl-8 font-metric")}
                  value={f.amount}
                  onChange={(e) => setF({ ...f, amount: e.target.value })}
                />
              </div>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-12">
            <div className="field sm:col-span-5">
              <Label htmlFor="cm-day">Day of month</Label>
              <Input
                id="cm-day"
                inputMode="numeric"
                maxLength={2}
                className={cn(FIELD, "font-mono tabular-nums")}
                value={f.day}
                onChange={(e) => setF({ ...f, day: e.target.value })}
                placeholder="10"
              />
            </div>
            <div className="field sm:col-span-7">
              <Label htmlFor="cm-account">Paid from</Label>
              <AccountSelect
                id="cm-account"
                className={FIELD}
                accounts={accounts}
                value={f.account}
                onChange={(v) => setF({ ...f, account: v })}
              />
            </div>
          </div>

          <div className="flex flex-col gap-2.5">
            <div className="field">
              <Label id="cm-cadence-label">How often</Label>
              <ChipGroup
                variant="segmented"
                label="How often"
                value={f.cadence}
                onChange={(v) => setF({ ...f, cadence: v })}
                options={[
                  { value: "monthly", label: "Monthly" },
                  { value: "yearly", label: "Yearly (set aside)" },
                  { value: "every", label: "Every few months" },
                ]}
              />
            </div>

            {f.cadence === "every" && (
              <div className="flex flex-col gap-3.5 rounded-input border border-separator bg-canvas p-3.5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <span className="text-label-sm text-muted-foreground">
                    Repeat interval
                  </span>
                  <Stepper
                    variant="compact"
                    label="Repeats every how many months"
                    value={f.every}
                    min={2}
                    max={11}
                    onChange={(n) => setF({ ...f, every: n })}
                    format={(n) => `Every ${n} months`}
                  />
                </div>
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-12">
                  <div className="field sm:col-span-7">
                    <Label id="cm-saving-label" className="text-body-sm">
                      Saving for it
                    </Label>
                    <ChipGroup
                      variant="segmented"
                      className="bg-card"
                      label="Saving for it"
                      value={f.saving}
                      onChange={(v) => setF({ ...f, saving: v })}
                      options={[
                        { value: "start", label: "Start saving now" },
                        { value: "saved", label: "Already saved up" },
                      ]}
                    />
                  </div>
                  {f.saving === "start" ? (
                    <div className="field sm:col-span-5">
                      <Label htmlFor="cm-save-from" className="text-body-sm">
                        Start saving from
                      </Label>
                      <Input
                        id="cm-save-from"
                        type="month"
                        className={cn(SMALL_FIELD, "h-10 font-mono")}
                        value={f.saveFrom || thisYearMonth()}
                        onChange={(e) => setF({ ...f, saveFrom: e.target.value })}
                      />
                    </div>
                  ) : (
                    <div className="field sm:col-span-5">
                      <Label htmlFor="cm-next-due" className="text-body-sm">
                        Next due (empty = this month)
                      </Label>
                      <Input
                        id="cm-next-due"
                        type="month"
                        className={cn(SMALL_FIELD, "h-10 font-mono")}
                        value={f.nextDue}
                        onChange={(e) => setF({ ...f, nextDue: e.target.value })}
                      />
                    </div>
                  )}
                </div>
                <p className="m-0 text-body-sm leading-snug text-muted-foreground">
                  {everyFewPreview(f, toPaise(f.amount), f.every)}
                </p>
              </div>
            )}

            {yearly && (
              <div
                role="radiogroup"
                aria-labelledby="cm-due-label"
                className="flex flex-col gap-2.5 rounded-input border border-separator bg-canvas p-3.5"
              >
                <div className="flex items-center justify-between gap-2">
                  <span id="cm-due-label" className="text-body-sm text-muted-foreground">
                    Due month{" "}
                    <span className="text-muted-foreground/70">(optional)</span>
                  </span>
                  <MonthChip
                    on={f.dueMonth === ""}
                    onPick={() => setF({ ...f, dueMonth: "" })}
                    className="px-2.5 py-1 font-sans"
                  >
                    Not sure
                  </MonthChip>
                </div>
                <div className="grid grid-cols-4 gap-1.5 sm:grid-cols-6">
                  {MONTHS.map((m, i) => (
                    <MonthChip
                      key={m}
                      on={f.dueMonth === String(i + 1)}
                      onPick={() => setF({ ...f, dueMonth: String(i + 1) })}
                      className="py-1.5"
                    >
                      {m}
                    </MonthChip>
                  ))}
                </div>
              </div>
            )}
          </div>

          <div className="field">
            <div className="flex items-center gap-1.5">
              <Label id="cm-bucket-label">Counts toward</Label>
              <InfoTip text={BUCKET_HELP[f.bucket]} />
            </div>
            <ChipGroup
              variant="segmented"
              label="Counts toward"
              value={f.bucket}
              onChange={(b) => setF({ ...f, bucket: b })}
              options={BUCKETS.map((b) => ({ value: b, label: BUCKET_LABEL[b] }))}
            />
          </div>

          <div className="field gap-2">
            <Label htmlFor="cm-category">Category</Label>
            <Select
              id="cm-category"
              className={FIELD}
              value={f.category}
              onChange={(e) => pickCategory(e.target.value)}
            >
              {CATEGORY_GROUPS.map((g) => (
                <optgroup key={g.label} label={g.label}>
                  {g.cats.map((c) => (
                    <option key={c} value={c}>
                      {catLabel(c)}
                    </option>
                  ))}
                </optgroup>
              ))}
            </Select>
            <div
              role="group"
              aria-label="Common categories"
              className="flex flex-wrap items-center gap-1.5"
            >
              <span className="mr-1 text-body-sm text-muted-foreground">Common:</span>
              {COMMON.map((c) => {
                const on = f.category === c;
                return (
                  <button
                    key={c}
                    type="button"
                    aria-pressed={on}
                    onClick={() => pickCategory(c)}
                    className={cn(
                      "rounded-[6px] border px-2.5 py-1 text-body-sm transition-colors duration-180 ease-state max-md:min-h-9",
                      on
                        ? "border-foreground/40 bg-raised text-foreground"
                        : "border-separator bg-canvas text-muted-foreground hover:text-foreground",
                    )}
                  >
                    {catLabel(c)}
                  </button>
                );
              })}
            </div>
          </div>

          <details className="group overflow-hidden rounded-input border border-separator bg-canvas">
            <summary className="flex cursor-pointer list-none items-center justify-between px-3.5 py-2.5 text-body-sm font-medium text-foreground transition-colors duration-180 ease-state hover:bg-raised/50 [&::-webkit-details-marker]:hidden">
              More: where it goes, start and end
              <ChevronDown
                aria-hidden
                className="h-4 w-4 text-muted-foreground transition-transform duration-180 ease-state group-open:rotate-180"
              />
            </summary>
            <div className="grid grid-cols-1 gap-3 border-t border-separator px-3.5 pb-3.5 pt-3 sm:grid-cols-3">
              <div className="field gap-1">
                <div className="flex items-center gap-1.5">
                  <Label htmlFor="cm-to">Goes into</Label>
                  <InfoTip text="For an RD or FD top-up: the account the money ends up in, so the projection grows it. Leave empty if the money just leaves (a SIP, a bill)." />
                </div>
                <AccountSelect
                  id="cm-to"
                  className={SMALL_FIELD}
                  accounts={accounts}
                  value={f.to}
                  onChange={(v) => setF({ ...f, to: v })}
                />
              </div>
              {/* A payment every few months saved up from now has its own "Start saving from" above. */}
              {(f.cadence !== "every" || f.saving !== "start") && (
                <div className="field gap-1">
                  <Label htmlFor="cm-start">Start</Label>
                  <Input
                    id="cm-start"
                    type="month"
                    className={cn(SMALL_FIELD, "font-mono")}
                    value={f.start}
                    onChange={(e) => setF({ ...f, start: e.target.value })}
                  />
                </div>
              )}
              <div className="field gap-1">
                <Label htmlFor="cm-end">End</Label>
                <Input
                  id="cm-end"
                  type="month"
                  className={cn(SMALL_FIELD, "font-mono")}
                  value={f.end}
                  onChange={(e) => setF({ ...f, end: e.target.value })}
                />
              </div>
            </div>
          </details>

          {error && (
            <p role="alert" className="m-0 text-sm text-destructive">
              {error}
            </p>
          )}
          <footer className="flex flex-wrap items-center justify-between gap-4 border-t border-separator pt-4">
            <ResetButton
              label="Clear"
              className="px-2.5 text-muted-foreground hover:bg-transparent hover:text-foreground"
              onReset={() => {
                setF(BLANK);
                setError(null);
              }}
            />
            <div className="flex items-center gap-2.5">
              <button
                type="button"
                onClick={onClose}
                className="h-9 rounded-input border border-separator bg-raised px-4 text-label-sm text-foreground transition-colors duration-180 ease-state hover:border-muted-foreground"
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={create.isPending}
                className="h-9 rounded-input bg-foreground px-5 text-label-sm text-background transition-opacity duration-180 ease-state hover:opacity-90 disabled:opacity-50"
              >
                Add fixed payment
              </button>
            </div>
          </footer>
        </form>
      </div>
    </div>
  );
}

// ---------- the section ----------

function Group({
  title,
  sub,
  rows,
  accounts,
}: {
  title: string;
  sub: string;
  rows: Commitment[];
  accounts: Account[];
}) {
  if (rows.length === 0) return null;
  const month = thisYearMonth();
  const total = rows.reduce((t, c) => t + (runsIn(c, month) ? monthlyShare(c) : 0), 0);
  return (
    <section aria-label={title} className="flex flex-col gap-2">
      <div className="flex flex-wrap items-baseline justify-between gap-x-4 px-1">
        <h3 className="headline m-0">
          {title}{" "}
          <span className="text-[13px] font-normal text-muted-foreground">{sub}</span>
        </h3>
        <span className="text-[13px] tabular-nums text-muted-foreground">
          {formatINR(total)} / month
        </span>
      </div>
      <ul className="ledger divide-y divide-separator overflow-hidden rounded-2xl bg-card">
        {rows.map((c) => (
          <CommitmentRow key={c.commitment_id} c={c} accounts={accounts} />
        ))}
      </ul>
    </section>
  );
}

export function FixedPayments({ accounts }: { accounts: Account[] }) {
  const { data: commitments } = useCommitments();
  const [adding, setAdding] = useState(false);
  const [filter, setFilter] = useState<Filter>("all");
  const all = commitments ?? [];
  const o = overview(all, thisYearMonth());
  const shown = byDay(all.filter((c) => matches(c, filter)));
  const count = (f: Filter) => all.filter((c) => matches(c, f)).length;
  const filters: { value: Filter; label: string }[] = [
    { value: "all", label: "All" },
    { value: "monthly", label: "Monthly" },
    { value: "set-aside", label: "Set-asides" },
    ...BUCKETS.map((b) => ({ value: b, label: BUCKET_LABEL[b] })),
  ];

  return (
    <div id="fixed" className="flex scroll-mt-24 flex-col gap-6">
      <section
        aria-labelledby="fixed-total"
        className="glass flex flex-col gap-4 rounded-2xl p-5"
      >
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="min-w-0">
            <h2 id="fixed-total" className="footnote m-0">
              Fixed payments each month
            </h2>
            <p className="m-0 flex flex-wrap items-baseline gap-x-2.5">
              <Figure
                paise={o.total_paise}
                format={formatINR}
                className="text-[34px] leading-[41px]"
              />
              <span className="text-[15px] text-muted-foreground">
                across {plural(o.active, "active payment")}
              </span>
            </p>
          </div>
          <button
            type="button"
            onClick={() => setAdding(true)}
            className="inline-flex h-10 items-center gap-1.5 rounded-pill border border-foreground bg-card px-4 text-label-md text-foreground transition-colors duration-180 ease-state hover:bg-raised"
          >
            <Plus className="h-4 w-4" aria-hidden />
            Add fixed payment
          </button>
        </div>

        {o.total_paise > 0 && (
          <>
            <div
              aria-hidden
              className="flex h-2.5 w-full gap-0.5 overflow-hidden rounded-full bg-fill"
            >
              {BAR_ORDER.filter((b) => o.byBucket[b] > 0).map((b) => (
                <div
                  key={b}
                  className="h-full transition-[width] duration-700 ease-out"
                  style={{
                    width: `${(o.byBucket[b] / o.total_paise) * 100}%`,
                    background: BUCKET_COLOR[b],
                  }}
                />
              ))}
            </div>
            <div className="grid gap-2 sm:grid-cols-3">
              {BAR_ORDER.map((b) => (
                <div
                  key={b}
                  className="flex items-center justify-between gap-2 rounded-xl bg-fill px-3 py-2 text-[13px]"
                >
                  <span className="flex items-center gap-2">
                    <i
                      aria-hidden
                      className="inline-block h-2.5 w-2.5 rounded-full"
                      style={{ background: BUCKET_COLOR[b] }}
                    />
                    {BUCKET_LABEL[b]}
                  </span>
                  <span className="tabular-nums">
                    {formatINR(o.byBucket[b])}{" "}
                    <span className="text-muted-foreground">
                      {Math.round((o.byBucket[b] / o.total_paise) * 100)}%
                    </span>
                  </span>
                </div>
              ))}
            </div>
            {o.byAccount.length > 0 && (
              <p className="footnote m-0">
                {o.byAccount
                  .map(
                    (a) =>
                      `${accountName(accounts, a.account_id)}: ${plural(a.count, "payment")}, ${formatINR(a.total_paise)} a month`,
                  )
                  .join(". ")}
                .
              </p>
            )}
          </>
        )}
      </section>

      {all.length === 0 ? (
        <p className="empty-note">
          Nothing yet. Add a SIP, the rent, a phone bill: anything paid on a
          fixed day.
        </p>
      ) : (
        <>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div
              role="group"
              aria-label="Show fixed payments"
              className="flex flex-wrap gap-1.5"
            >
              {filters.map((fl) => {
                const on = filter === fl.value;
                return (
                  <button
                    key={fl.value}
                    type="button"
                    aria-pressed={on}
                    onClick={() => setFilter(fl.value)}
                    className={cn(
                      "inline-flex min-h-9 items-center gap-1.5 rounded-full px-3.5 text-[14px] transition-colors",
                      on
                        ? "bg-brand-tint font-semibold text-brand-ink"
                        : "bg-fill text-muted-foreground hover:text-foreground",
                    )}
                  >
                    {fl.label}
                    <span className="text-[12px] tabular-nums opacity-70">
                      {count(fl.value)}
                    </span>
                  </button>
                );
              })}
            </div>
            <span className="footnote">By due day</span>
          </div>

          {shown.length === 0 ? (
            <p className="empty-note">No fixed payments match this filter.</p>
          ) : (
            <>
              <Group
                title="Monthly debits"
                sub="paid straight out every month"
                rows={shown.filter((c) => cadenceOf(c) === "monthly")}
                accounts={accounts}
              />
              <Group
                title="Yearly and every few months"
                sub="a share set aside each month"
                rows={shown.filter((c) => cadenceOf(c) === "set-aside")}
                accounts={accounts}
              />
            </>
          )}
        </>
      )}

      {adding && (
        <AddPaymentDialog accounts={accounts} onClose={() => setAdding(false)} />
      )}
    </div>
  );
}
