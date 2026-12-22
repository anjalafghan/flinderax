import { useState } from "react";

import { Button } from "@/components/ui/button";
import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Panel, SectionHead } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { PlanSettings, SettingsBody } from "@/services/generated";
import { formatPercent, paiseToInput } from "@/utils/money";
import { SETTING_LABELS, useResetSettings, useSaveSettings, useSettings } from "./api";

const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

interface Fields {
  spending: string;
  allocDay: string;
  floor: string;
  months: string;
  weekStart: string;
  autoPost: boolean;
  verifiedIncome: boolean;
  calendarMonths: boolean;
  green: string;
  paysNext: string;
  holders: string;
}

function fieldsFrom(d: PlanSettings): Fields {
  return {
    spending: d.spending_bps != null ? formatPercent(d.spending_bps) : d.spending_paise == null ? "" : paiseToInput(d.spending_paise),
    allocDay: String(d.allocation_day),
    floor: d.savings_floor_paise == null ? "" : paiseToInput(d.savings_floor_paise),
    months: String(d.recovery_months),
    weekStart: String(d.week_start),
    autoPost: d.auto_post,
    verifiedIncome: d.verified_income_only ?? false,
    calendarMonths: d.calendar_months ?? false,
    green: d.green_per_week_paise == null ? "" : paiseToInput(d.green_per_week_paise),
    paysNext: d.pays_next_month_from_day ? String(d.pays_next_month_from_day) : "",
    holders: d.holder_names ?? "",
  };
}

const wholeIn = (text: string, lo: number, hi: number): number | null => {
  const t = text.trim();
  if (!/^\d{1,2}$/.test(t)) return null;
  const n = Number(t);
  return n >= lo && n <= hi ? n : null;
};

/**
 * The typed fields as the server's body, or what is wrong with them. The allowance, the savings floor
 * and a good week go as typed: the server reads the rupees (or the share) and names a figure it can't.
 */
function check(f: Fields): SettingsBody | string {
  const allocDay = wholeIn(f.allocDay, 1, 31);
  if (allocDay === null) return "The savings move day is 1 to 31.";
  const months = wholeIn(f.months, 1, 24);
  if (months === null) return "Pay an overspend back over 1 to 24 months.";
  const paysNext = f.paysNext.trim() ? wholeIn(f.paysNext, 1, 31) : 0;
  if (paysNext === null) return "The pay day is 1 to 31 (empty for the usual).";
  return {
    // Empty: the usual share. Empty floor: none. Empty good week: the usual.
    spending: f.spending.trim(),
    spending_paise: null,
    spending_bps: null,
    savings_floor: f.floor.trim(),
    savings_floor_paise: null,
    green_per_week: f.green.trim(),
    allocation_day: allocDay,
    recovery_months: months,
    week_start: Number(f.weekStart),
    auto_post: f.autoPost,
    verified_income_only: f.verifiedIncome,
    calendar_months: f.calendarMonths,
    pays_next_month_from_day: paysNext,
    holder_names: f.holders,
  };
}

/**
 * The form is filled from the server once, and again only when a save or a reset has landed (the
 * parent starts it afresh) or when the server's settings change under a form nobody has touched. A
 * background refetch never overwrites what is being typed.
 */
function SettingsForm({ data, onSaved }: { data: PlanSettings; onSaved: () => void }) {
  const [f, setF] = useState(() => fieldsFrom(data));
  const [seen, setSeen] = useState(data);
  if (data !== seen) {
    const untouched = JSON.stringify(f) === JSON.stringify(fieldsFrom(seen));
    setSeen(data);
    if (untouched) setF(fieldsFrom(data));
  }
  const [error, setError] = useState<string | null>(null);
  const save = useSaveSettings();
  const reset = useResetSettings();
  const L = SETTING_LABELS;
  const set = (k: keyof Fields) => (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement>) => setF({ ...f, [k]: e.target.value });
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const body = check(f);
    if (typeof body === "string") return setError(body);
    setError(null);
    save.submit(body, onSaved);
  };
  const serverError = save.error?.message ?? reset.error?.message;
  return (
    <form onSubmit={submit} noValidate aria-label="Settings" className="flex flex-col gap-4">
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="set-spending">{L.spending_paise}</Label>
        <Input id="set-spending" inputMode="decimal" value={f.spending} onChange={set("spending")} placeholder="18875 or 25%" />
        <p className="m-0 text-body-sm text-muted-foreground">An amount, or a share of your income like 25%. Empty is the usual share.</p>
      </div>
      <div className="grid grid-cols-2 gap-3">
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor="set-alloc">{L.allocation_day}</Label>
          <Input id="set-alloc" inputMode="numeric" maxLength={2} value={f.allocDay} onChange={set("allocDay")} />
        </div>
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor="set-months">{L.recovery_months}</Label>
          <Input id="set-months" inputMode="numeric" maxLength={2} value={f.months} onChange={set("months")} />
        </div>
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="set-floor">{L.savings_floor_paise}</Label>
        <MoneyInput id="set-floor" value={f.floor} onChange={set("floor")} placeholder="No floor" />
        <p className="m-0 text-body-sm text-muted-foreground">Savings that card bills must never eat.</p>
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="set-green">{L.green_per_week_paise}</Label>
        <MoneyInput id="set-green" value={f.green} onChange={set("green")} placeholder="The usual" />
      </div>
      <div className="grid grid-cols-2 gap-3">
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor="set-week">{L.week_start}</Label>
          <Select id="set-week" value={f.weekStart} onChange={set("weekStart")}>
            {DAYS.map((d, i) => (
              <option key={d} value={i}>
                {d}
              </option>
            ))}
          </Select>
        </div>
        <div className="flex min-w-0 flex-col gap-1.5">
          <Label htmlFor="set-pays-next">{L.pays_next_month_from_day}</Label>
          <Input id="set-pays-next" inputMode="numeric" maxLength={2} value={f.paysNext} onChange={set("paysNext")} placeholder="The usual" />
        </div>
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="set-holders">{L.holder_names}</Label>
        <textarea
          id="set-holders"
          rows={3}
          value={f.holders}
          onChange={set("holders")}
          className="w-full rounded-[10px] border-0 bg-fill px-3.5 py-2 text-[17px] text-foreground focus-visible:outline-none md:text-[15px]"
        />
        <p className="m-0 text-body-sm text-muted-foreground">One per line: money to or from them is a transfer between your own accounts.</p>
      </div>
      <label className="flex min-h-11 items-start gap-3">
        <input type="checkbox" className="mt-1 h-5 w-5 accent-foreground" checked={f.calendarMonths} onChange={(e) => setF({ ...f, calendarMonths: e.target.checked })} />
        <span className="text-body-md text-foreground">
          {L.calendar_months}
          <span className="block text-body-sm text-muted-foreground">Your own spending and Dates run over the same days. Pay that comes at the end of a month is for the next one.</span>
        </span>
      </label>
      <label htmlFor="set-auto-post" className="flex min-h-11 items-start gap-3">
        <input
          id="set-auto-post"
          type="checkbox"
          className="mt-1 h-5 w-5 accent-foreground"
          checked={f.autoPost}
          onChange={(e) => setF({ ...f, autoPost: e.target.checked })}
        />
        <span className="text-body-md text-foreground">{L.auto_post}</span>
      </label>
      <label className="flex min-h-11 items-start gap-3">
        <input type="checkbox" className="mt-1 h-5 w-5 accent-foreground" checked={f.verifiedIncome}
          onChange={(e) => setF({ ...f, verifiedIncome: e.target.checked })} />
        <span>{L.verified_income_only}. Use a bank alert, statement or confirmed balance. Scheduled fixed payments can still post.</span>
      </label>
      {(error ?? serverError) && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {error ?? serverError}
        </p>
      )}
      <div className="flex flex-wrap justify-end gap-2">
        <ConfirmButton type="button" disabled={reset.isPending} confirmLabel="Tap again to reset" onConfirm={() => reset.submit({}, onSaved)}>
          Reset to defaults
        </ConfirmButton>
        <Button type="submit" variant="solid" disabled={save.isPending}>
          Save settings
        </Button>
      </div>
    </form>
  );
}

/** Settings (old `PlanPage.tsx` SettingsSection): the allowance, the savings move and the rest. */
export function SettingsSection() {
  const { data, error } = useSettings();
  // Bumped once a save or a reset has landed, so the form is filled again from what the server holds.
  const [filled, setFilled] = useState(0);
  return (
    <section aria-labelledby="settings-h" className="flex flex-col gap-3">
      <SectionHead id="settings-h" title="Settings" />
      <Panel as="div">
        {error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {error.message}
          </p>
        )}
        {data && <SettingsForm key={filled} data={data} onSaved={() => setFilled((n) => n + 1)} />}
      </Panel>
    </section>
  );
}
