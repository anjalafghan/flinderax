import { useId, useState, type FormEvent } from "react";

import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { MoneyInput } from "@/components/ui/money-input";
import { Panel, pillClass, SectionHead } from "@/components/ui/panel";
import type { EmiRow } from "@/services/generated";
import { cn } from "@/utils/cn";
import { refusalField } from "@/services/api";
import { formatPaiseFixed, paiseToInput } from "@/utils/money";
import { SaveAnyway } from "../SaveAnyway";
import { useCreateEmi, useDeleteEmi, useUpdateEmi, type EmiBody } from "./api";
import { Labelled } from "@/components/ui/labelled";
import { buttonPad } from "./styles";

function EmiForm({ cardId, emi, onDone }: { cardId: string; emi?: EmiRow; onDone: () => void }) {
  const create = useCreateEmi();
  const update = useUpdateEmi();
  const write = emi ? update : create;
  const ids = useId();
  const [label, setLabel] = useState(emi?.label ?? "");
  const [monthly, setMonthly] = useState(emi ? paiseToInput(emi.monthly_paise) : "");
  const [principal, setPrincipal] = useState(emi ? paiseToInput(emi.remaining_principal_paise) : "");
  const [months, setMonths] = useState(emi ? String(emi.months_left) : "");
  const [typed, setTyped] = useState<{ field: string; message: string } | null>(null);
  // A refusal of a figure is shown beside it; any other under the form, beside "Both are real, save".
  const refusedAt = write.twice ? null : refusalField(write.error);
  const errorFor = (f: string) => (typed?.field === f ? typed.message : refusedAt === f ? (write.error?.message ?? null) : null);

  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (write.isPending) return;
    if (!label.trim()) return setTyped({ field: "label", message: "Give the EMI a name" });
    if (!monthly.trim()) return setTyped({ field: "monthly", message: "Type the monthly amount in rupees" });
    if (!principal.trim()) return setTyped({ field: "remaining_principal", message: "Type what is still owed in rupees" });
    if (!/^\d{1,3}$/.test(months.trim())) return setTyped({ field: "months", message: "Type the months left, like 12" });
    setTyped(null);
    const body: EmiBody = { label: label.trim(), monthly: monthly.trim(), remaining_principal: principal.trim(), months_left: Number(months) };
    if (emi) body.emi_id = emi.emi_id;
    else body.card_id = cardId;
    write.submit(body, onDone);
  };

  return (
    <form
      aria-label={emi ? `Edit ${emi.label}` : "Add an EMI"}
      onSubmit={submit}
      onChange={() => {
        setTyped(null);
        if (write.error) write.reset();
      }}
      noValidate
      className="flex flex-col gap-4"
    >
      <Labelled id={`${ids}-label`} label="Name" error={errorFor("label")}>
        {(p) => <Input {...p} value={label} maxLength={100} placeholder="Phone EMI" onChange={(e) => setLabel(e.target.value)} />}
      </Labelled>
      <Labelled id={`${ids}-monthly`} label="Each month (₹)" error={errorFor("monthly")}>
        {(p) => <MoneyInput {...p} value={monthly} onChange={(e) => setMonthly(e.target.value)} className="font-mono" />}
      </Labelled>
      <Labelled id={`${ids}-principal`} label="Still owed (₹)" error={errorFor("remaining_principal")}>
        {(p) => <MoneyInput {...p} value={principal} onChange={(e) => setPrincipal(e.target.value)} className="font-mono" />}
      </Labelled>
      <Labelled id={`${ids}-months`} label="Months left" error={errorFor("months")}>
        {(p) => <Input {...p} inputMode="numeric" autoComplete="off" value={months} placeholder="12" onChange={(e) => setMonths(e.target.value)} />}
      </Labelled>
      {write.error && refusedAt !== "monthly" && refusedAt !== "remaining_principal" && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {write.error.message}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        <button type="submit" className={cn(pillClass, buttonPad())} disabled={write.isPending}>
          {write.isPending ? "Saving…" : emi ? "Save" : "Add EMI"}
        </button>
        <SaveAnyway write={write} />
        <button type="button" className={cn(pillClass, buttonPad())} onClick={onDone}>
          Cancel
        </button>
      </div>
    </form>
  );
}

/** A card's EMIs: what each costs a month and what is left, with add, edit and delete. */
export function Emis({ cardId, emis }: { cardId: string; emis: EmiRow[] }) {
  const del = useDeleteEmi();
  // "new", an EMI's id, or nothing.
  const [open, setOpen] = useState<string | null>(null);
  const close = () => setOpen(null);
  return (
    <section aria-labelledby="emis-h" className="flex flex-col gap-3">
      <SectionHead id="emis-h" title="EMIs" note={emis.length === 1 ? "1 EMI" : `${emis.length} EMIs`} />
      <Panel as="div" className="flex flex-col gap-3">
        {emis.length === 0 && open !== "new" && <p className="m-0 text-body-md text-muted-foreground">No EMIs on this card.</p>}
        {emis.length > 0 && (
          <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {emis.map((e) => (
              <li key={e.emi_id} className="flex flex-col gap-3 py-2.5">
                {open === e.emi_id ? (
                  <EmiForm cardId={cardId} emi={e} onDone={close} />
                ) : (
                  <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                    <div className="flex min-w-40 flex-1 flex-col">
                      <span className="text-body-md text-foreground">{e.label}</span>
                      <span className="text-body-sm text-muted-foreground">
                        {e.months_left === 0 ? "Finished" : `${e.months_left} ${e.months_left === 1 ? "month" : "months"} left`} · {formatPaiseFixed(e.remaining_principal_paise)} owed
                      </span>
                    </div>
                    <span className="font-mono text-metric-md tabular-nums text-foreground">{formatPaiseFixed(e.monthly_paise)} / month</span>
                    <button type="button" className={cn(pillClass, "min-h-11 px-4")} aria-label={`Edit ${e.label}`} onClick={() => setOpen(e.emi_id)}>
                      Edit
                    </button>
                    <ConfirmButton size="sm" disabled={del.isPending} aria-label={`Delete ${e.label}`} confirmLabel="Delete this EMI?" onConfirm={() => del.submit({ emi_id: e.emi_id })}>
                      Delete
                    </ConfirmButton>
                  </div>
                )}
              </li>
            ))}
          </ul>
        )}
        {del.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {del.error.message}
          </p>
        )}
        {open === "new" ? (
          <EmiForm cardId={cardId} onDone={close} />
        ) : (
          <div>
            <button type="button" className={cn(pillClass, buttonPad())} onClick={() => setOpen("new")}>
              Add an EMI
            </button>
          </div>
        )}
      </Panel>
    </section>
  );
}
