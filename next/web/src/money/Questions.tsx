import { useState } from "react";

import { MoneyInput } from "@/components/ui/money-input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { toast } from "@/components/ui/toast";
import type { AnswerPart, QuestionView } from "@/services/generated";
import { paiseToInput, toPaise } from "@/utils/money";
import { useAnswer, useClearAnswer, useQuestions } from "./api";
import { inr } from "./format";
import { Picker } from "./picker/Picker";
import { type Pot, fromPart, guessFrom, potWords, saidText, step1, step2, toAnswer } from "./picker/choices";

/** Money that left the reserve: "₹2,380 to <payee> on 8 Dec. What was it?" */
export function Questions() {
  const q = useQuestions();
  // The Undo on a toast outlives the card (an answered question moves to "answered"), so it is held here.
  const clear = useClearAnswer();
  const list = q.data ?? [];
  if (q.error)
    return (
      <Panel role="alert" className="text-body-md text-accent-red">
        The questions didn't load: {q.error.message}
      </Panel>
    );
  if (q.isPending || list.length === 0) return null;
  const open = list.filter((x) => x.answered_paise < x.amount_paise);
  const answered = list.filter((x) => x.answered_paise >= x.amount_paise);
  return (
    <section id="questions" aria-labelledby="questions-h" className="flex flex-col gap-3 scroll-mt-4">
      <SectionHead id="questions-h" title="What was it?" note={open.length > 0 ? `${open.length} to answer` : "All answered"} />
      {open.map((x) => (
        <Question key={x.txn_id} q={x} onUndo={() => clear.submit({ txn_id: x.txn_id })} />
      ))}
      {answered.map((x) => (
        <Answered key={x.txn_id} q={x} />
      ))}
    </section>
  );
}

const payeeOf = (q: QuestionView) => q.merchant?.trim() || "Unknown payee";

function Question({ q, onUndo }: { q: QuestionView; onUndo: () => void }) {
  const answer = useAnswer();
  // Parts kept from an answer that no longer fits (after an undo) open the split pre-filled.
  // Earlier parts start the split; the server says when the question is open again (M6).
  const [splitting, setSplitting] = useState(q.parts.length > 0);
  // Money from before is answered for what is still open of it.
  const due = q.amount_paise - q.answered_paise;
  const before = q.txn_id.startsWith("before:");
  const send = (parts: AnswerPart[], dates: boolean, said: string) =>
    answer.submit(dates ? { txn_id: q.txn_id, parts, dates } : { txn_id: q.txn_id, parts }, () =>
      toast(said, { action: { label: "Undo", onClick: onUndo } }),
    );
  const pick = (pot: Pot, value: string) => {
    if (pot === "split") return setSplitting(true);
    setSplitting(false);
    send([toAnswer(pot, value, due)], pot === "date", `${potWords(pot)}: ${payeeOf(q)}`);
  };
  return (
    <Panel as="article" id={`question-${q.txn_id}`} className="surface-enter flex flex-col gap-3">
      <Picker
        source="reserve"
        payee={payeeOf(q)}
        amount={due}
        on={q.on}
        heading={before ? q.text : undefined}
        // A reopened answer is finished in the split, so that is the pot standing out.
        guess={q.parts.length > 0 ? "split" : guessFrom("reserve", q.merchant)}
        choices={q.choices}
        without={before ? ["date"] : []}
        pending={answer.isPending}
        onPick={pick}
      />
      <p className="m-0 text-body-sm text-muted-foreground">From {q.account_name}</p>
      {q.reopened && <p className="m-0 text-body-sm text-muted-foreground">Open again, earlier parts pre-filled</p>}
      {splitting && <Split q={q} due={due} pending={answer.isPending} onSave={(parts) => send(parts, false, `Split: ${payeeOf(q)}`)} start={q.parts} />}
      {answer.error && <p className="m-0 text-body-sm text-accent-red">{answer.error.message}</p>}
    </Panel>
  );
}

type Row = { pot: Pot; amount: string; pick: string };

/** A new row's pick: Saved or invested starts on its first way, the rest on nothing. */
const firstPick = (pot: Pot, q: QuestionView) => (pot === "saved" ? (step2(pot, q.choices)[0]?.value ?? "") : "");

/** Rows of (pot, amount, pick); saved only once they add up to the debit. A date is one whole answer, so not a part. */
function Split({ q, due, pending, onSave, start = [] }: { q: QuestionView; due: number; pending: boolean; onSave: (p: AnswerPart[]) => void; start?: AnswerPart[] }) {
  const pots = step1("reserve", q.choices).filter((p) => p !== "split" && p !== "date");
  const first = pots[0] ?? "saved";
  const [rows, setRows] = useState<Row[]>(
    start.length > 0 ? start.map((p) => ({ ...fromPart(p), amount: paiseToInput(p.amount_paise) })) : [{ pot: first, amount: "", pick: firstPick(first, q) }],
  );
  const set = (i: number, r: Partial<Row>) => setRows(rows.map((x, j) => (j === i ? { ...x, ...r } : x)));
  const amounts = rows.map((r) => toPaise(r.amount));
  const sum = amounts.reduce<number>((s, a) => s + (a ?? 0), 0);
  const needsPick = (r: Row) => (r.pot === "goal" || r.pot === "bill") && !r.pick;
  const valid = amounts.every((a) => a !== null && a > 0) && rows.every((r) => !needsPick(r));
  const left = due - sum;
  return (
    <div className="flex flex-col gap-2">
      {rows.map((r, i) => {
        const n = i + 1;
        const names = step2(r.pot, q.choices);
        return (
          <div key={i} className="flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center">
            <Select aria-label={`What part ${n} was`} value={r.pot} onChange={(e) => set(i, { pot: e.target.value as Pot, pick: firstPick(e.target.value as Pot, q) })} className="sm:max-w-[16rem]">
              {pots.map((p) => (
                <option key={p} value={p}>
                  {potWords(p)}
                </option>
              ))}
            </Select>
            <MoneyInput aria-label={`Amount ${n}`} value={r.amount} onChange={(e) => set(i, { amount: e.target.value })} className="w-32" />
            {names.length > 0 && (
              <Select aria-label={`Which one, part ${n}`} value={r.pick} onChange={(e) => set(i, { pick: e.target.value })} className="sm:max-w-[14rem]">
                <option value="">{r.pot === "bill" ? "Pick the payment" : r.pot === "goal" ? "Pick what you bought" : "Pick one"}</option>
                {names.map((p) => (
                  <option key={p.value} value={p.value}>
                    {p.label}
                  </option>
                ))}
              </Select>
            )}
          </div>
        );
      })}
      <div className="flex flex-wrap items-center gap-2">
        <button type="button" className={`${pillClass} min-h-11`} onClick={() => setRows([...rows, { pot: first, amount: "", pick: firstPick(first, q) }])}>
          Add a part
        </button>
        <button
          type="button"
          className={`${pillClass} min-h-11`}
          disabled={pending || !valid || left !== 0}
          onClick={() => onSave(rows.map((r, i) => toAnswer(r.pot, r.pick, amounts[i]!)))}
        >
          Save the split
        </button>
        <span className="font-mono text-label-sm tabular-nums text-muted-foreground">
          {left === 0 ? `Adds up to ${inr(due)}` : left > 0 ? `${inr(left)} still to place` : `${inr(-left)} too much`}
        </span>
      </div>
    </div>
  );
}

function Answered({ q }: { q: QuestionView }) {
  const clear = useClearAnswer();
  const said = saidText(q);
  return (
    <Panel as="article" id={`question-${q.txn_id}`} className="flex flex-wrap items-center justify-between gap-2">
      <div className="flex min-w-0 flex-col gap-0.5">
        <p className="m-0 text-body-md text-foreground">{q.text}</p>
        {said && <p className="m-0 text-body-sm text-muted-foreground">Answered: {said}</p>}
      </div>
      <button type="button" className={`${pillClass} min-h-11`} disabled={clear.isPending} onClick={() => clear.submit({ txn_id: q.txn_id })}>
        Clear the answer
      </button>
    </Panel>
  );
}
