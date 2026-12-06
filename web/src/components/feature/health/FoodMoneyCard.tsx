import { useState, type FormEvent } from "react";
import { toast } from "@/components/ui/toast";

import { Button } from "@/components/ui/button";
import { ResetButton } from "@/components/ui/reset-button";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { rate, rupees } from "@/services/checkin";
import { ordersPerWeek, useSaveDietCap, type FoodMoney } from "@/services/diet";
import { toPaise, paiseToInput } from "@/utils/money";

const SECTION =
  "relative flex h-full flex-col gap-5 overflow-hidden glass rounded-2xl p-5";
const MONTH_NAMES = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
];

const monthName = (ym: string) => MONTH_NAMES[Number(ym.slice(5)) - 1] ?? ym;

/** Eating out and groceries for each of the last six months: one stacked bar per month, on one shared scale. */
function MonthBars({ money }: { money: FoodMoney }) {
  const peak = Math.max(
    1,
    ...money.months.map((m) => m.eating_out_paise + m.groceries_paise),
  );
  const last = money.months[money.months.length - 1];
  const summary = last
    ? `Eating out and groceries for the last six months. This month eating out is ${rupees(last.eating_out_paise)} and groceries ${rupees(last.groceries_paise)}.`
    : "No food spending yet.";

  return (
    <ul role="img" aria-label={summary} className="ledger divide-y divide-separator">
      {money.months.map((m) => (
        <li
          key={m.month}
          title={`${m.delivery_orders} ${m.delivery_orders === 1 ? "order" : "orders"}`}
          className="grid grid-cols-[2.5rem_1fr_auto] items-center gap-3 py-2 first:pt-0 last:pb-0"
        >
          <span className="text-[13px] text-muted-foreground">
            {monthName(m.month)}
          </span>
          <span className="flex h-2 gap-0.5 overflow-hidden rounded-full bg-fill">
            {m.eating_out_paise > 0 && (
              <span
                className="h-full bg-coral"
                style={{ width: `${(m.eating_out_paise / peak) * 100}%` }}
              />
            )}
            {m.groceries_paise > 0 && (
              <span
                className="h-full bg-mint"
                style={{ width: `${(m.groceries_paise / peak) * 100}%` }}
              />
            )}
          </span>
          <span className="w-32 text-right text-[13px] tabular-nums">
            {rupees(m.eating_out_paise)}
            <span className="text-muted-foreground"> · </span>
            {rupees(m.groceries_paise)}
          </span>
        </li>
      ))}
    </ul>
  );
}

/** The food money card: six months of spend, the eating-out share, delivery frequency and an optional cap. */
export function FoodMoneyCard({ money }: { money: FoodMoney }) {
  const save = useSaveDietCap();
  const [cap, setCap] = useState(
    money.cap_paise === null ? "" : paiseToInput(money.cap_paise),
  );
  const [error, setError] = useState<string | null>(null);

  const share =
    money.eating_out_share_bps === null
      ? "Not enough food spending in the last 90 days to measure yet."
      : `Eating out is ${rate(money.eating_out_share_bps)} of food over the last 90 days.`;

  const onSubmit = (e: FormEvent) => {
    e.preventDefault();
    const text = cap.trim();
    let next: number | null = null;
    if (text !== "") {
      const paise = toPaise(text);
      if (paise === null || paise <= 0) {
        setError(
          "Enter an amount in rupees, or leave it blank to clear the cap.",
        );
        return;
      }
      next = paise;
    }
    setError(null);
    save.mutate(next, {
      onSuccess: () =>
        toast.success(
          next === null ? "Eating-out cap cleared." : "Eating-out cap saved.",
        ),
      onError: (err) =>
        toast.error(err.message || "Couldn't save the cap. Try again."),
    });
  };

  const saved = money.cap_paise === null ? "" : paiseToInput(money.cap_paise);

  return (
    <section aria-labelledby="health-money-title" className={SECTION}>
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-1">
          <h2 id="health-money-title" className="m-0 title-2">
            Food money
          </h2>
          <p className="m-0 text-sm text-muted-foreground">
            <span>{share}</span>{" "}
            <span>{`About ${ordersPerWeek(money.delivery_per_week_x100)} orders a week over the last 90 days.`}</span>
          </p>
        </div>
        <p className="m-0 flex shrink-0 flex-col gap-1 text-[12px] text-muted-foreground">
          <span className="inline-flex items-center gap-1.5">
            <span aria-hidden className="h-2 w-2 rounded-full bg-coral" />
            Out
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span aria-hidden className="h-2 w-2 rounded-full bg-mint" />
            Groceries
          </span>
        </p>
      </div>

      <MonthBars money={money} />

      <form
        className="mt-auto flex flex-col gap-2 border-t border-separator pt-4"
        onSubmit={onSubmit}
        noValidate
      >
        <Label htmlFor="diet-cap" className="text-[13px]">
          Monthly cap on eating out (blank for none)
        </Label>
        <div className="flex items-center gap-2">
          <MoneyInput
            id="diet-cap"
            value={cap}
            placeholder="No cap"
            className="flex-1"
            aria-invalid={error ? true : undefined}
            aria-describedby={error ? "diet-cap-error" : undefined}
            onChange={(e) => setCap(e.target.value)}
          />
          <Button type="submit" disabled={save.isPending}>
            Save cap
          </Button>
        </div>
        {error && (
          <p
            id="diet-cap-error"
            role="alert"
            className="m-0 text-sm text-destructive"
          >
            {error}
          </p>
        )}
        {cap !== saved && (
          <ResetButton
            label="Undo my edits"
            className="self-start"
            onReset={() => {
              setCap(saved);
              setError(null);
            }}
          />
        )}
      </form>
    </section>
  );
}
