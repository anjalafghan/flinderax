import { useQueryClient } from "@tanstack/react-query";

import { toast } from "@/components/ui/toast";
import type { PickWrite, PotChoice, TxnRow } from "@/services/generated";
import { useAnswer, useClearAnswer, useQuestions } from "../api";
import { goalKeys, useBoughtGoal } from "../goals/api";
import { useBought } from "../wants/api";
import { Picker } from "./Picker";

/**
 * "What was it?" on a transaction row (S5-R7, R8): money from HDFC or a card files the row, buys an
 * envelope or a goal; money from Kotak answers its question. Nothing for other rows. The pots and
 * what each writes come from the server (`rules::money::picker`).
 */
export function RowPicker({ t, payee, category, pending, onFile }: { t: TxnRow; payee: string; category: string; pending: boolean; onFile: (category: string) => void }) {
  if (t.direction !== "debit") return null;
  if (t.account_side === "spending" || t.account_side === "card") return <BankPicker t={t} payee={payee} category={category} filing={pending} onFile={onFile} />;
  if (t.account_side === "reserve") return <KotakPicker t={t} payee={payee} />;
  return null;
}

/** `filing`: the row is being filed under a category (the page owns that write), so a tap waits. */
function BankPicker({ t, payee, category, filing, onFile }: { t: TxnRow; payee: string; category: string; filing: boolean; onFile: (category: string) => void }) {
  const qc = useQueryClient();
  const envelope = useBought();
  const goal = useBoughtGoal();
  if (!t.picker) return null;
  const pending = filing || envelope.isPending || goal.isPending;
  const pick = (_pot: PotChoice, w: PickWrite | null) => {
    if (w?.route === "update") onFile(w.body.category);
    else if (w?.route === "envelope")
      envelope.submit(w.body, () => {
        // The envelope is put away or starts over: the goals list is read again.
        void qc.invalidateQueries({ queryKey: goalKeys.goals });
        toast.success(`Marked bought: ${payee}`);
      });
    else if (w?.route === "goal") goal.submit(w.body, () => toast.success(`Marked bought: ${payee}`));
  };
  return (
    <Picker
      payee={payee}
      amount={t.amount_paise}
      on={t.occurred_on}
      heading={null}
      guess={t.guess ?? "myself"}
      pots={t.picker}
      category={{ current: category, suggested: t.suggested_category }}
      pending={pending}
      onPick={pick}
    />
  );
}

/** A Kotak withdrawal's row: its question's own pots, answered the same way as under "What was it?". */
function KotakPicker({ t, payee }: { t: TxnRow; payee: string }) {
  const questions = useQuestions();
  const answer = useAnswer();
  const clear = useClearAnswer();
  const q = Array.isArray(questions.data) ? questions.data.find((x) => x.txn_id === t.txn_id && x.due_paise > 0) : undefined;
  if (!q) return null;
  const pick = (pot: PotChoice, w: PickWrite | null) => {
    if (w?.route !== "answer") return;
    answer.submit(w.body, () => toast(`${pot.label}: ${payee}`, { action: { label: "Undo", onClick: () => clear.submit({ txn_id: q.txn_id }) } }));
  };
  return (
    <Picker
      payee={payee}
      amount={q.due_paise}
      on={q.on}
      heading={null}
      guess={t.guess ?? q.guess}
      pots={q.picker}
      without={["split"]}
      pending={answer.isPending}
      onPick={pick}
    />
  );
}
