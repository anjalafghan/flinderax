import { useState } from "react";

import { MoneyInput } from "@/components/ui/money-input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { AnswerPart, QuestionView } from "@/services/generated";
import { cn } from "@/utils/cn";
import { paiseToInput, toPaise } from "@/utils/money";
import { useAnswer, useClearAnswer, useQuestions } from "./api";
import { inr } from "./format";
import { type Choice, choiceLabel, fromPart, needsPick, offered, part, picks, saidText } from "./words";

/** Money that left the reserve: "₹2,380 left Kotak on 8 Dec. What was it?" */
export function Questions() {
  const q = useQuestions();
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
    <section aria-labelledby="questions-h" className="flex flex-col gap-3">
      <SectionHead id="questions-h" title="What was it?" note={open.length > 0 ? `${open.length} to answer` : "All answered"} />
      {open.map((x) => (
        <Question key={x.txn_id} q={x} />
      ))}
      {answered.map((x) => (
        <Answered key={x.txn_id} q={x} />
      ))}
    </section>
  );
}

/** The one-tap default stands out (inverted), the rest are plain pills. */
const primary = cn(pillClass, "bg-foreground text-background hover:bg-foreground");

function Question({ q }: { q: QuestionView }) {
  const answer = useAnswer();
  // Parts kept from an answer that no longer fits (after an undo) open the split pre-filled.
  // Earlier parts start the split; the server says when the question is open again (M6).
  const [mode, setMode] = useState<{ choice: Choice } | "split" | null>(q.parts.length > 0 ? "split" : null);
  const [pick, setPick] = useState("");
  // Money from before is answered for what is still open of it.
  const due = q.amount_paise - q.answered_paise;
  const before = q.txn_id.startsWith("before:");
  const send = (parts: AnswerPart[], dates = false) => answer.submit(dates ? { txn_id: q.txn_id, parts, dates } : { txn_id: q.txn_id, parts });
  const choose = (c: Choice) => {
    if (needsPick(c)) {
      setPick("");
      setMode({ choice: c });
    } else send([part(c, due, "")], c === "dates");
  };
  const single = mode !== null && mode !== "split" ? mode.choice : null;
  return (
    <Panel as="article" id={`question-${q.txn_id}`} className="surface-enter flex flex-col gap-3">
      <p className="m-0 text-body-md font-semibold text-foreground">{q.text}</p>
      {q.reopened && <p className="m-0 text-body-sm text-muted-foreground">Open again, earlier parts pre-filled</p>}
      {q.merchant && <p className="m-0 text-body-sm text-muted-foreground">{q.merchant}</p>}
      <div className="flex flex-wrap gap-2">
        {offered(q.choices, before).map((c, i) => (
          <button key={c} type="button" className={i === 0 ? primary : pillClass} disabled={answer.isPending} aria-pressed={single === c} onClick={() => choose(c)}>
            {choiceLabel(c, q.choices)}
          </button>
        ))}
        {q.choices.split && (
          <button type="button" className={pillClass} aria-pressed={mode === "split"} onClick={() => setMode("split")}>
            Split
          </button>
        )}
      </div>
      {single && (
        <div className="flex flex-wrap items-center gap-2">
          <Select aria-label={single === "fixed" ? "Which fixed payment" : "What you saved for"} value={pick} onChange={(e) => setPick(e.target.value)} className="max-w-xs">
            <option value="">{single === "fixed" ? "Pick the payment" : "Pick what you bought"}</option>
            {picks(single, q.choices).map((p) => (
              <option key={p.value} value={p.value}>
                {p.label}
              </option>
            ))}
          </Select>
          <button type="button" className={pillClass} disabled={answer.isPending || pick === ""} onClick={() => send([part(single, due, pick)])}>
            Save
          </button>
        </div>
      )}
      {mode === "split" && <Split q={q} due={due} pending={answer.isPending} onSave={send} start={q.parts} />}
      {answer.error && <p className="m-0 text-body-sm text-accent-red">{answer.error.message}</p>}
    </Panel>
  );
}

type Row = { choice: Choice; amount: string; pick: string };

/** Rows of (choice, amount, pick); saved only once they add up to the debit. */
function Split({ q, due, pending, onSave, start = [] }: { q: QuestionView; due: number; pending: boolean; onSave: (p: AnswerPart[]) => void; start?: AnswerPart[] }) {
  const options = offered(q.choices, true);
  const first = options[0] ?? "invested";
  const [rows, setRows] = useState<Row[]>(
    start.length > 0 ? start.map((p) => ({ ...fromPart(p), amount: paiseToInput(p.amount_paise) })) : [{ choice: first, amount: "", pick: "" }],
  );
  const set = (i: number, r: Partial<Row>) => setRows(rows.map((x, j) => (j === i ? { ...x, ...r } : x)));
  const amounts = rows.map((r) => toPaise(r.amount));
  const sum = amounts.reduce<number>((s, a) => s + (a ?? 0), 0);
  const valid = amounts.every((a) => a !== null && a > 0) && rows.every((r) => !needsPick(r.choice) || r.pick !== "");
  const left = due - sum;
  return (
    <div className="flex flex-col gap-2">
      {rows.map((r, i) => {
        const n = i + 1;
        const names = picks(r.choice, q.choices);
        return (
          <div key={i} className="flex flex-wrap items-center gap-2">
            <Select aria-label={`What part ${n} was`} value={r.choice} onChange={(e) => set(i, { choice: e.target.value as Choice, pick: "" })} className="max-w-[16rem]">
              {options.map((c) => (
                <option key={c} value={c}>
                  {choiceLabel(c, q.choices)}
                </option>
              ))}
            </Select>
            <MoneyInput aria-label={`Amount ${n}`} value={r.amount} onChange={(e) => set(i, { amount: e.target.value })} className="w-32" />
            {names.length > 0 && (
              <Select aria-label={`Which one, part ${n}`} value={r.pick} onChange={(e) => set(i, { pick: e.target.value })} className="max-w-[14rem]">
                <option value="">{r.choice === "fixed" ? "Pick the payment" : "Pick what you bought"}</option>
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
        <button type="button" className={pillClass} onClick={() => setRows([...rows, { choice: first, amount: "", pick: "" }])}>
          Add a part
        </button>
        <button
          type="button"
          className={pillClass}
          disabled={pending || !valid || left !== 0}
          onClick={() => onSave(rows.map((r, i) => part(r.choice, amounts[i]!, r.pick)))}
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
      <button type="button" className={pillClass} disabled={clear.isPending} onClick={() => clear.submit({ txn_id: q.txn_id })}>
        Clear the answer
      </button>
    </Panel>
  );
}
