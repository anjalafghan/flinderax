import { useId, useState, type FormEvent, type ReactNode } from "react";

import { ConfirmButton } from "@/components/ui/confirm-button";
import { Input } from "@/components/ui/input";
import { MoneyInput } from "@/components/ui/money-input";
import { Button } from "@/components/ui/button";
import { Panel, SectionHead } from "@/components/ui/panel";
import { toast } from "@/components/ui/toast";
import { OtherActions } from "@/components/ui/unsaved";
import { useTyped } from "@/hooks/useTyped";
import type { EmiRow } from "@/services/generated";
import { refusalField } from "@/services/api";
import { formatPaiseFixed, paiseToInput } from "@/utils/money";
import { SaveAnyway } from "../SaveAnyway";
import { useCreateEmi, useDeleteEmi, useUpdateEmi, type EmiBody } from "./api";
import { Labelled } from "@/components/ui/labelled";

/** `which`: the "Which card" field, when a new EMI is added from under the cards. */
export function EmiForm({ cardId, emi, onDone, which }: { cardId: string; emi?: EmiRow; onDone: () => void; which?: ReactNode }) {
  const del = useDeleteEmi();
  const create = useCreateEmi();
  const update = useUpdateEmi();
  const write = emi ? update : create;
  const ids = useId();
  const changes = useTyped();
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
    write.submit(body, () => {
      toast.success("Saved");
      onDone();
    });
  };

  return (
    <form
      aria-label={emi ? `Edit ${emi.label}` : "Add an EMI"}
      onSubmit={submit}
      onChange={() => {
        setTyped(null);
        if (write.error) write.reset();
      }}
      {...changes.watch}
      noValidate
      className="flex flex-col gap-4"
    >
      {which}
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
      <div className="flex flex-wrap justify-end gap-2">
        <Button type="button" variant="ghost" onClick={onDone}>
          Cancel
        </Button>
        <SaveAnyway write={write} />
        <Button type="submit" variant="solid" disabled={write.isPending}>
          {write.isPending ? "Saving…" : emi ? "Save" : "Add EMI"}
        </Button>
      </div>
      {emi && (
        <OtherActions waiting={changes.typed}>
          <ConfirmButton disabled={del.isPending || write.isPending} confirmLabel="Delete this EMI?" onConfirm={() => del.submit({ emi_id: emi.emi_id }, onDone)}>
            Delete EMI
          </ConfirmButton>
          {del.error && <p role="alert" className="m-0 text-body-sm text-accent-red">{del.error.message}</p>}
        </OtherActions>
      )}
    </form>
  );
}

/** A card's EMIs: what each costs a month and what is left. A row opens its form. */
export function Emis({ emis, onOpen }: { emis: EmiRow[]; onOpen: (emi: EmiRow) => void }) {
  return (
    <section aria-labelledby="emis-h" className="flex flex-col gap-3">
      <SectionHead id="emis-h" title="EMIs" note={emis.length === 1 ? "1 EMI" : `${emis.length} EMIs`} />
      <Panel as="div">
        {emis.length === 0 ? (
          <p className="m-0 text-body-md text-muted-foreground">No EMIs on this card.</p>
        ) : (
          <ul className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {emis.map((e) => (
              <li key={e.emi_id}>
                <button type="button" aria-haspopup="dialog" aria-label={`Edit ${e.label}`} onClick={() => onOpen(e)} className="flex min-h-14 w-full flex-wrap items-center gap-x-3 gap-y-1 py-2.5 text-left hover:bg-raised">
                  <span className="flex min-w-40 flex-1 flex-col">
                    <span className="text-body-md text-foreground">{e.label}</span>
                    <span className="text-body-sm text-muted-foreground">
                      {e.months_left === 0 ? "Finished" : `${e.months_left} ${e.months_left === 1 ? "month" : "months"} left`} · {formatPaiseFixed(e.remaining_principal_paise)} owed
                    </span>
                  </span>
                  <span className="font-mono text-metric-md tabular-nums text-foreground">{formatPaiseFixed(e.monthly_paise)} / month</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </Panel>
    </section>
  );
}
