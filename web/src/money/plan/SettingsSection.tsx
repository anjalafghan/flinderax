import { useState, type ReactNode } from "react";

import { SettingSheet } from "./SettingSheet";
import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { MoneyInput } from "@/components/ui/money-input";
import { Panel, SectionHead } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { toast } from "@/components/ui/toast";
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

const check44 = "mt-1 h-5 w-5 accent-foreground";
const onOff = (on: boolean) => (on ? "On" : "Off");

/** One setting: its label, what it is now, a word on what it does, and its control once opened. */
type Setting = { label: string; now: string; hint?: string; control: ReactNode };

/** The endpoint takes all settings. Merge the one being edited with the latest read of the rest. */
function SettingsForm({ data }: { data: PlanSettings }) {
  const [draft, setDraft] = useState<Partial<Fields>>({});
  const [open, setOpen] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const save = useSaveSettings();
  const reset = useResetSettings();
  const L = SETTING_LABELS;
  const now = fieldsFrom(data);
  const f = { ...now, ...draft };
  const rupees = (typed: string, none: string) => (typed ? `₹${typed}` : none);
  const set = (k: keyof Fields) => (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement>) => setDraft({ [k]: e.target.value });
  const tick = (k: "autoPost" | "verifiedIncome" | "calendarMonths", label: string) => (
    <label className="flex min-h-11 items-start gap-3">
      <input type="checkbox" className={check44} checked={f[k]} onChange={(e) => setDraft({ [k]: e.target.checked })} />
      <span className="text-body-md text-foreground">{label}</span>
    </label>
  );
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const body = check(f);
    if (typeof body === "string") return setError(body);
    setError(null);
    save.submit(body, () => {
      toast.success("Saved");
      setOpen(null);
    });
  };
  const show = (label: string) => {
    setDraft({});
    setError(null);
    save.reset();
    setOpen(label);
  };

  const rows: Setting[] = [
    {
      label: L.spending_paise,
      now: !now.spending ? "The usual share" : now.spending.endsWith("%") ? `${now.spending} of your income` : rupees(now.spending, ""),
      hint: "An amount, or a share of your income like 25%. Empty is the usual share.",
      control: <Input aria-label={L.spending_paise} inputMode="decimal" value={f.spending} onChange={set("spending")} placeholder="18875 or 25%" />,
    },
    {
      label: L.calendar_months!,
      now: onOff(now.calendarMonths),
      hint: "Your own spending and Dates run over the same days. Pay that comes at the end of a month is for the next one.",
      control: tick("calendarMonths", L.calendar_months!),
    },
    { label: L.allocation_day, now: `Day ${now.allocDay}`, control: <Input aria-label={L.allocation_day} inputMode="numeric" maxLength={2} value={f.allocDay} onChange={set("allocDay")} /> },
    {
      label: L.savings_floor_paise,
      now: rupees(now.floor, "No floor"),
      hint: "Savings that card bills must never eat.",
      control: <MoneyInput aria-label={L.savings_floor_paise} value={f.floor} onChange={set("floor")} placeholder="No floor" />,
    },
    { label: L.recovery_months, now: now.months, control: <Input aria-label={L.recovery_months} inputMode="numeric" maxLength={2} value={f.months} onChange={set("months")} /> },
    { label: L.green_per_week_paise, now: rupees(now.green, "The usual"), control: <MoneyInput aria-label={L.green_per_week_paise} value={f.green} onChange={set("green")} placeholder="The usual" /> },
    {
      label: L.week_start,
      now: DAYS[Number(now.weekStart)] ?? "",
      control: (
        <Select aria-label={L.week_start} value={f.weekStart} onChange={set("weekStart")}>
          {DAYS.map((d, i) => (
            <option key={d} value={i}>
              {d}
            </option>
          ))}
        </Select>
      ),
    },
    {
      label: L.pays_next_month_from_day!,
      now: now.paysNext ? `Day ${now.paysNext}` : "The usual",
      control: <Input aria-label={L.pays_next_month_from_day} inputMode="numeric" maxLength={2} value={f.paysNext} onChange={set("paysNext")} placeholder="The usual" />,
    },
    { label: L.auto_post, now: onOff(now.autoPost), control: tick("autoPost", L.auto_post) },
    {
      label: L.verified_income_only!,
      now: onOff(now.verifiedIncome),
      hint: "Use a bank alert, statement or confirmed balance. Scheduled fixed payments can still post.",
      control: tick("verifiedIncome", L.verified_income_only!),
    },
    {
      label: L.holder_names!,
      now: now.holders.split("\n").filter(Boolean).join(", ") || "None",
      hint: "One per line: money to or from them is a transfer between your own accounts.",
      control: (
        <textarea
          aria-label={L.holder_names}
          rows={3}
          value={f.holders}
          onChange={set("holders")}
          className="w-full rounded-[10px] border-0 bg-fill px-3.5 py-2 text-[17px] text-foreground focus-visible:outline-none md:text-[15px]"
        />
      ),
    },
  ];
  const editing = rows.find((r) => r.label === open);
  return (
    <div className="flex flex-col gap-4">
      <ul aria-label="Settings" className="m-0 list-none divide-y divide-separator p-0">
        {rows.map((r) => (
          <li key={r.label}>
            <button type="button" aria-haspopup="dialog" onClick={() => show(r.label)} className="flex min-h-14 w-full items-center justify-between gap-3 py-2 text-left">
              <span className="flex min-w-0 flex-col">
                <span className="text-label-md text-foreground">{r.label}</span>
                <span className="truncate text-body-sm text-muted-foreground">{r.now}</span>
              </span>
              <span className="shrink-0 text-label-sm text-foreground underline underline-offset-2">Change</span>
            </button>
          </li>
        ))}
      </ul>
      {editing && <SettingSheet {...editing} error={error ?? save.error?.message} pending={save.isPending} onSubmit={submit} onDone={() => setOpen(null)} />}
      {reset.error && <p role="alert" className="m-0 text-body-sm text-accent-red">{reset.error.message}</p>}
      <ConfirmButton type="button" className="self-start" disabled={reset.isPending} confirmLabel="Tap again to reset" onConfirm={() => reset.submit({})}>
        Reset to defaults
      </ConfirmButton>
    </div>
  );
}

export function SettingsSection() {
  const { data, error } = useSettings();
  return (
    <section aria-labelledby="settings-h" className="flex flex-col gap-3">
      <SectionHead as="h3" id="settings-h" title="Settings" />
      <Panel as="div">
        {error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {error.message}
          </p>
        )}
        {data && <SettingsForm data={data} />}
      </Panel>
    </section>
  );
}
