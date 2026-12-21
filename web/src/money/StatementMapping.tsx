import { useState } from "react";

import { Input } from "@/components/ui/input";
import { pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";

// The server's shapes for the column mapping (rules/statement.rs); not in generated.ts.
export type SignRule = { kind: "separate_columns" } | { kind: "negative_is_debit" } | { kind: "cr_suffix" } | { kind: "dr_cr_column"; column: number };
export type Mapping = {
  header_row: number;
  date: number;
  narration: number;
  debit: number | null;
  credit: number | null;
  amount: number | null;
  sign: SignRule;
  balance: number | null;
  reference: number | null;
  date_order: "dmy" | "mdy" | "ymd";
};
export type StatementPreview = {
  preview: { header_row: number; rows: string[][]; guessed: Mapping | null };
  signature: string;
  known_profile: boolean;
};
export type MappingDraft = { mapping: Mapping; saveProfile: boolean; label: string };

const NONE = "";
const SIGNS: { value: SignRule["kind"]; label: string }[] = [
  { value: "separate_columns", label: "Separate paid and received columns" },
  { value: "negative_is_debit", label: "One amount, minus means paid" },
  { value: "cr_suffix", label: "One amount, Cr means received" },
];

const fieldClass = "flex flex-col gap-1 text-label-md text-foreground";

/** Pick which column holds what, with the file's header and first rows to look at. */
export function MappingForm({
  preview,
  pending,
  onSubmit,
  onCancel,
}: {
  preview: StatementPreview;
  pending: boolean;
  onSubmit: (d: MappingDraft) => void;
  onCancel: () => void;
}) {
  const { header_row, rows, guessed } = preview.preview;
  const header = rows[0] ?? [];
  const sample = rows.slice(1, 6);
  const col = (n: number | null | undefined) => (n === null || n === undefined ? NONE : String(n));
  const [date, setDate] = useState(col(guessed?.date));
  const [narration, setNarration] = useState(col(guessed?.narration));
  const [debit, setDebit] = useState(col(guessed?.debit));
  const [credit, setCredit] = useState(col(guessed?.credit));
  const [amount, setAmount] = useState(col(guessed?.amount));
  const [balance, setBalance] = useState(col(guessed?.balance));
  const [reference, setReference] = useState(col(guessed?.reference));
  const [sign, setSign] = useState<SignRule["kind"]>(guessed?.sign.kind === "dr_cr_column" ? "separate_columns" : (guessed?.sign.kind ?? "separate_columns"));
  const [order, setOrder] = useState<Mapping["date_order"]>(guessed?.date_order ?? "dmy");
  const [save, setSave] = useState(!preview.known_profile);
  const [label, setLabel] = useState("");
  const n = (v: string) => (v === NONE ? null : Number(v));
  const separate = sign === "separate_columns";
  const ready = date !== NONE && narration !== NONE && (separate ? debit !== NONE || credit !== NONE : amount !== NONE);
  const submit = () => {
    if (!ready) return;
    const rule: SignRule =
      guessed?.sign.kind === "dr_cr_column" && !separate ? guessed.sign : ({ kind: sign } as SignRule);
    const mapping: Mapping = {
      header_row,
      date: Number(date),
      narration: Number(narration),
      debit: separate ? n(debit) : null,
      credit: separate ? n(credit) : null,
      amount: separate ? null : n(amount),
      sign: rule,
      balance: n(balance),
      reference: n(reference),
      date_order: order,
    };
    onSubmit({ mapping, saveProfile: save, label: label.trim() });
  };
  const picker = (name: string, value: string, set: (v: string) => void, optional = true) => (
    <label className={fieldClass}>
      {name}
      <Select value={value} onChange={(e) => set(e.target.value)}>
        <option value={NONE}>{optional ? "None" : "Choose a column"}</option>
        {header.map((h, i) => (
          <option key={i} value={String(i)}>
            {h.trim() || `Column ${i + 1}`}
          </option>
        ))}
      </Select>
    </label>
  );
  return (
    <div role="group" aria-label="Choose the columns" className="surface-enter flex flex-col gap-3">
      <div className="overflow-x-auto">
        <table className="w-full border-collapse text-body-sm text-foreground">
          <thead>
            <tr>
              {header.map((h, i) => (
                <th key={i} className="border-b border-separator px-2 py-1 text-left font-medium">
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {sample.map((r, ri) => (
              <tr key={ri}>
                {r.map((c, ci) => (
                  <td key={ci} className="border-b border-separator px-2 py-1 text-muted-foreground">
                    {c}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="grid gap-3 sm:grid-cols-2">
        {picker("Date column", date, setDate, false)}
        {picker("Narration column", narration, setNarration, false)}
        <label className={fieldClass}>
          How the amount is given
          <Select value={sign} onChange={(e) => setSign(e.target.value as SignRule["kind"])}>
            {SIGNS.map((s) => (
              <option key={s.value} value={s.value}>
                {s.label}
              </option>
            ))}
          </Select>
        </label>
        <label className={fieldClass}>
          Date order
          <Select value={order} onChange={(e) => setOrder(e.target.value as Mapping["date_order"])}>
            <option value="dmy">Day, month, year</option>
            <option value="mdy">Month, day, year</option>
            <option value="ymd">Year, month, day</option>
          </Select>
        </label>
        {separate ? (
          <>
            {picker("Paid column", debit, setDebit)}
            {picker("Received column", credit, setCredit)}
          </>
        ) : (
          picker("Amount column", amount, setAmount, false)
        )}
        {picker("Balance column", balance, setBalance)}
        {picker("Reference column", reference, setReference)}
      </div>
      <label className="flex min-h-11 items-center gap-1.5 text-body-sm text-foreground">
        <input type="checkbox" checked={save} onChange={(e) => setSave(e.target.checked)} />
        Remember this layout for files like this
      </label>
      {save && (
        <label className={fieldClass}>
          Name for this layout
          <Input value={label} maxLength={60} placeholder="Statement layout" onChange={(e) => setLabel(e.target.value)} />
        </label>
      )}
      <div className="flex gap-2">
        <button type="button" className={pillClass} disabled={!ready || pending} onClick={submit}>
          Import with these columns
        </button>
        <button type="button" className={pillClass} onClick={onCancel}>
          Cancel
        </button>
      </div>
    </div>
  );
}
