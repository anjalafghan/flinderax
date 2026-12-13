import { useState } from "react";

import { MoneyInput } from "@/components/ui/money-input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { AnswerKind, AnswerPart, Choices, QuestionView } from "@/services/generated";
import { paiseToInput, toPaise } from "@/utils/money";
import { useAnswer, useClearAnswer, useQuestions } from "./api";
import { inr } from "./format";

/** The five answers, in the words the page uses. */
function kindLabel(kind: AnswerKind, choices: Choices): string {
  switch (kind) {
    case "want":
      return "A want";
    case "want_from_savings":
      return "A want, from savings";
    case "need":
      return "A need or a bill";
    case "invested":
      return "Invested";
    case "moved_to_spending":
      return `Moved to ${choices.spending_account ?? "spending"}`;
  }
}

/** What a part may name: a want names its envelope; a need may name a goal or a bill. */
function picks(kind: AnswerKind, c: Choices): { value: string; label: string }[] {
  if (kind === "want") return c.want_goals.map((g) => ({ value: `goal:${g.id}`, label: g.name }));
  if (kind === "need")
    return [
      ...c.need_goals.map((g) => ({ value: `goal:${g.id}`, label: g.name })),
      ...c.bills.map((b) => ({ value: `bill:${b.id}`, label: b.name })),
    ];
  return [];
}

function part(kind: AnswerKind, amount_paise: number, pick: string): AnswerPart {
  return {
    kind,
    amount_paise,
    goal_id: pick.startsWith("goal:") ? pick.slice(5) : null,
    commitment_id: pick.startsWith("bill:") ? pick.slice(5) : null,
  };
}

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

function Question({ q }: { q: QuestionView }) {
  const answer = useAnswer();
  // Parts kept from an answer that no longer fits (after an undo) open the split pre-filled.
  // Earlier parts start the split; the server says when the question is open again (M6).
  const [mode, setMode] = useState<{ kind: AnswerKind } | "split" | null>(q.parts.length > 0 ? "split" : null);
  const [pick, setPick] = useState("");
  // Money from before is answered for what is still open of it.
  const due = q.amount_paise - q.answered_paise;
  const send = (parts: AnswerPart[]) => answer.submit({ txn_id: q.txn_id, parts });
  const choose = (kind: AnswerKind) => {
    if (kind === "want" || kind === "need") {
      setPick("");
      setMode({ kind });
    } else send([part(kind, due, "")]);
  };
  const single = mode !== null && mode !== "split" ? mode.kind : null;
  return (
    <Panel as="article" id={`question-${q.txn_id}`} className="surface-enter flex flex-col gap-3">
      <p className="m-0 text-body-md font-semibold text-foreground">{q.text}</p>
      {q.reopened && <p className="m-0 text-body-sm text-muted-foreground">Open again, earlier parts pre-filled</p>}
      {q.merchant && <p className="m-0 text-body-sm text-muted-foreground">{q.merchant}</p>}
      <div className="flex flex-wrap gap-2">
        {q.choices.kinds.map((k) => (
          <button key={k} type="button" className={pillClass} disabled={answer.isPending} aria-pressed={single === k} onClick={() => choose(k)}>
            {kindLabel(k, q.choices)}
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
          <Select aria-label={single === "want" ? "Which want" : "Which need or bill"} value={pick} onChange={(e) => setPick(e.target.value)} className="max-w-xs">
            <option value="">{single === "want" ? "Pick the want" : "Not one in particular"}</option>
            {picks(single, q.choices).map((p) => (
              <option key={p.value} value={p.value}>
                {p.label}
              </option>
            ))}
          </Select>
          <button
            type="button"
            className={pillClass}
            disabled={answer.isPending || (single === "want" && pick === "")}
            onClick={() => send([part(single, due, pick)])}
          >
            Save
          </button>
        </div>
      )}
      {mode === "split" && <Split q={q} due={due} pending={answer.isPending} onSave={send} start={q.parts} />}
      {answer.error && <p className="m-0 text-body-sm text-accent-red">{answer.error.message}</p>}
    </Panel>
  );
}

type Row = { kind: AnswerKind; amount: string; pick: string };

/** Rows of (kind, amount, pick); saved only once they add up to the debit. */
function Split({ q, due, pending, onSave, start = [] }: { q: QuestionView; due: number; pending: boolean; onSave: (p: AnswerPart[]) => void; start?: AnswerPart[] }) {
  const first = q.choices.kinds[0] ?? "invested";
  const [rows, setRows] = useState<Row[]>(
    start.length > 0
      ? start.map((p) => ({ kind: p.kind, amount: paiseToInput(p.amount_paise), pick: p.goal_id ? `goal:${p.goal_id}` : p.commitment_id ? `bill:${p.commitment_id}` : "" }))
      : [{ kind: first, amount: "", pick: "" }],
  );
  const set = (i: number, r: Partial<Row>) => setRows(rows.map((x, j) => (j === i ? { ...x, ...r } : x)));
  const amounts = rows.map((r) => toPaise(r.amount));
  const sum = amounts.reduce<number>((s, a) => s + (a ?? 0), 0);
  const valid = amounts.every((a) => a !== null && a > 0) && rows.every((r) => r.kind !== "want" || r.pick !== "");
  const left = due - sum;
  return (
    <div className="flex flex-col gap-2">
      {rows.map((r, i) => {
        const n = i + 1;
        const options = picks(r.kind, q.choices);
        return (
          <div key={i} className="flex flex-wrap items-center gap-2">
            <Select aria-label={`What part ${n} was`} value={r.kind} onChange={(e) => set(i, { kind: e.target.value as AnswerKind, pick: "" })} className="max-w-[14rem]">
              {q.choices.kinds.map((k) => (
                <option key={k} value={k}>
                  {kindLabel(k, q.choices)}
                </option>
              ))}
            </Select>
            <MoneyInput aria-label={`Amount ${n}`} value={r.amount} onChange={(e) => set(i, { amount: e.target.value })} className="w-32" />
            {options.length > 0 && (
              <Select aria-label={`Which one, part ${n}`} value={r.pick} onChange={(e) => set(i, { pick: e.target.value })} className="max-w-[14rem]">
                <option value="">{r.kind === "want" ? "Pick the want" : "Not one in particular"}</option>
                {options.map((p) => (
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
        <button type="button" className={pillClass} onClick={() => setRows([...rows, { kind: first, amount: "", pick: "" }])}>
          Add a part
        </button>
        <button
          type="button"
          className={pillClass}
          disabled={pending || !valid || left !== 0}
          onClick={() => onSave(rows.map((r, i) => part(r.kind, amounts[i]!, r.pick)))}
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
  const said = q.parts.map((p) => `${kindLabel(p.kind, q.choices)} ${inr(p.amount_paise)}`).join(", ");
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
