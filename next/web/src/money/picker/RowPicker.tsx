import { useQueryClient } from "@tanstack/react-query";
import { useMemo } from "react";

import { toast } from "@/components/ui/toast";
import type { TxnRow } from "@/services/generated";
import { useAnswer, useClearAnswer, useQuestions } from "../api";
import { useCommitments } from "../fixed/api";
import { goalKeys, useBoughtGoal, useGoals } from "../goals/api";
import { useBought } from "../wants/api";
import { Picker } from "./Picker";
import { type Pot, bankChoices, guessFrom, potWords, toAnswer, toWrite } from "./choices";

/**
 * "What was it?" on a transaction row (S5-R7, R8): money from HDFC or a card files the row, buys an
 * envelope or a goal; money from Kotak answers its question. Nothing for other rows.
 */
export function RowPicker({ t, payee, category, pending, onFile }: { t: TxnRow; payee: string; category: string; pending: boolean; onFile: (category: string) => void }) {
  if (t.direction !== "debit") return null;
  if (t.account_side === "spending" || t.account_side === "card") return <BankPicker t={t} payee={payee} category={category} filing={pending} onFile={onFile} />;
  if (t.account_side === "reserve") return <KotakPicker t={t} payee={payee} />;
  return null;
}

/** `filing`: the row is being filed under a category (the page owns that write), so a tap waits. */
function BankPicker({ t, payee, category, filing, onFile }: { t: TxnRow; payee: string; category: string; filing: boolean; onFile: (category: string) => void }) {
  const goals = useGoals();
  const fixed = useCommitments();
  const qc = useQueryClient();
  const envelope = useBought();
  const goal = useBoughtGoal();
  const choices = useMemo(
    () => bankChoices(Array.isArray(goals.data?.goals) ? goals.data.goals : [], Array.isArray(fixed.data) ? fixed.data : []),
    [goals.data, fixed.data],
  );
  const pending = filing || envelope.isPending || goal.isPending;
  const pick = (pot: Pot, value: string) => {
    const w = toWrite(pot, value, { txn_id: t.txn_id, category, amount_paise: t.amount_paise });
    if (w.route === "update") onFile(w.body.category!);
    else if (w.route === "envelope")
      envelope.submit(w.body, () => {
        // The envelope is put away or starts over: the goals list is read again.
        void qc.invalidateQueries({ queryKey: goalKeys.goals });
        toast.success(`Marked bought: ${payee}`);
      });
    else goal.submit(w.body, () => toast.success(`Marked bought: ${payee}`));
  };
  return (
    <Picker
      source="bank"
      payee={payee}
      amount={t.amount_paise}
      on={t.occurred_on}
      heading={null}
      guess={guessFrom("bank", t.note, t.merchant)}
      choices={choices}
      category={{ current: category, suggested: t.suggested_category }}
      pending={pending}
      onPick={pick}
    />
  );
}

/** A Kotak withdrawal's row: its question's own choices, answered the same way as under "What was it?". */
function KotakPicker({ t, payee }: { t: TxnRow; payee: string }) {
  const questions = useQuestions();
  const answer = useAnswer();
  const clear = useClearAnswer();
  const q = Array.isArray(questions.data) ? questions.data.find((x) => x.txn_id === t.txn_id && x.answered_paise < x.amount_paise) : undefined;
  if (!q) return null;
  const due = q.amount_paise - q.answered_paise;
  const pick = (pot: Pot, value: string) => {
    if (pot === "split") return;
    answer.submit(pot === "date" ? { txn_id: q.txn_id, parts: [toAnswer(pot, value, due)], dates: true } : { txn_id: q.txn_id, parts: [toAnswer(pot, value, due)] }, () =>
      toast(`${potWords(pot)}: ${payee}`, { action: { label: "Undo", onClick: () => clear.submit({ txn_id: q.txn_id }) } }),
    );
  };
  return (
    <Picker
      source="reserve"
      payee={payee}
      amount={due}
      on={q.on}
      heading={null}
      guess={guessFrom("reserve", t.note, t.merchant)}
      choices={q.choices}
      without={["split"]}
      pending={answer.isPending}
      onPick={pick}
    />
  );
}
