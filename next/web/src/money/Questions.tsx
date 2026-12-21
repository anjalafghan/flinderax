import { useEffect, useState } from "react";

import { MoneyInput } from "@/components/ui/money-input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { toast } from "@/components/ui/toast";
import type { AnswerPartIn, AnswerWrite, PickWrite, PickerPot, PotChoice, QuestionView } from "@/services/generated";
import { paiseToInput } from "@/utils/money";
import { useAnswer, useClearAnswer, useQuestions, useSplitTally } from "./api";
import { inr } from "./format";
import { Picker } from "./picker/Picker";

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
  const open = list.filter((x) => x.due_paise > 0);
  const answered = list.filter((x) => x.due_paise === 0);
  return (
    <section id="questions" aria-labelledby="questions-h" className="flex flex-col gap-3 scroll-mt-24">
      <SectionHead id="questions-h" title="What was it?" note={open.length > 0 ? `${open.length} to answer` : "All answered"} />
      {open.map((x) => (
        <Question key={x.txn_id} q={x} onUndo={() => clear.submit({ txn_id: x.txn_id })} />
      ))}
      {answered.length > 0 && (
        <details>
          <summary className="min-h-11 cursor-pointer py-3 text-body-md">Past answers ({answered.length})</summary>
          <div className="flex flex-col gap-3">
            {answered.map((x) => <Answered key={x.txn_id} q={x} />)}
          </div>
        </details>
      )}
    </section>
  );
}

const payeeOf = (q: QuestionView) => q.merchant?.trim() || "Unknown payee";

function Question({ q, onUndo }: { q: QuestionView; onUndo: () => void }) {
  const answer = useAnswer();
  // Parts kept from an answer that no longer fits (after an undo) open the split pre-filled.
  // Earlier parts start the split; the server says when the question is open again (M6).
  const [splitting, setSplitting] = useState(q.parts.length > 0);
  // Money from before is answered for what is still open of it (the server's `due_paise`).
  const due = q.due_paise;
  const before = q.txn_id.startsWith("before:");
  const send = (body: AnswerWrite | { txn_id: string; parts: AnswerPartIn[] }, said: string) => answer.submit(body, () => toast(said, { action: { label: "Undo", onClick: onUndo } }));
  const pick = (pot: PotChoice, w: PickWrite | null) => {
    if (pot.finish === "split") return setSplitting(true);
    if (w?.route !== "answer") return;
    setSplitting(false);
    send(w.body, `${pot.label}: ${payeeOf(q)}`);
  };
  return (
    <Panel as="article" id={`question-${q.txn_id}`} className="surface-enter flex flex-col gap-3">
      <Picker
        payee={payeeOf(q)}
        amount={due}
        on={q.on}
        heading={before ? q.text : undefined}
        guess={q.guess}
        pots={q.picker}
        pending={answer.isPending}
        onPick={pick}
      />
      <p className="m-0 text-body-sm text-muted-foreground">From {q.account_name}</p>
      {q.reopened && <p className="m-0 text-body-sm text-muted-foreground">Open again, earlier parts pre-filled</p>}
      {splitting && <Split q={q} due={due} pending={answer.isPending} onSave={(parts) => send({ txn_id: q.txn_id, parts }, `Split: ${payeeOf(q)}`)} />}
      {answer.error && <p className="m-0 text-body-sm text-accent-red">{answer.error.message}</p>}
    </Panel>
  );
}

type Row = { pot: PickerPot; amount: string; pick: string };

/** A new row's pick: Saved or invested starts on its first way, the rest on nothing. */
const firstPick = (pot: PotChoice | undefined) => (pot?.pot === "saved" ? (pot.options[0]?.value ?? "") : "");

/** A row's part, as the server's pot says (its pick's write, else the pot's own), for the amount as typed; null until one is picked. */
function partOf(pot: PotChoice | undefined, pick: string, amount: string): AnswerPartIn | null {
  const w = pot?.options.find((o) => o.value === pick)?.write ?? pot?.write;
  const part = w?.route === "answer" ? w.body.parts[0] : undefined;
  if (!part) return null;
  return { kind: part.kind, goal_id: part.goal_id, commitment_id: part.commitment_id, amount: amount.trim() };
}

/**
 * Rows of (pot, amount, pick). The amounts go as typed: the server reads the rupees and refuses
 * parts that don't add up to the debit. A date is one whole answer, so not a part (the server's `in_split`).
 */
/** How long typing must pause before the split's total is asked for. */
const TALLY_PAUSE_MS = 300;

/** `value`, once it has stayed the same for `ms` (compared by its JSON). */
function useSettled<T>(value: T, ms: number): T {
  const [settled, setSettled] = useState(value);
  const key = JSON.stringify(value);
  useEffect(() => {
    const t = setTimeout(() => setSettled(JSON.parse(key) as T), ms);
    return () => clearTimeout(t);
  }, [key, ms]);
  return settled;
}

function Split({ q, due, pending, onSave }: { q: QuestionView; due: number; pending: boolean; onSave: (p: AnswerPartIn[]) => void }) {
  const pots = q.picker.filter((p) => p.in_split);
  const potOf = (pot: PickerPot) => pots.find((p) => p.pot === pot);
  const first = pots[0];
  const fresh = (): Row => ({ pot: first?.pot ?? "saved", amount: "", pick: firstPick(first) });
  const [rows, setRows] = useState<Row[]>(q.start.length > 0 ? q.start.map((p) => ({ pot: p.pot, pick: p.pick, amount: paiseToInput(p.amount_paise) })) : [fresh()]);
  const set = (i: number, r: Partial<Row>) => setRows(rows.map((x, j) => (j === i ? { ...x, ...r } : x)));
  const parts = rows.map((r) => partOf(potOf(r.pot), r.pick, r.amount));
  const valid = rows.every((r) => r.amount.trim() !== "") && parts.every((p) => p !== null);
  // The running total is the server's. Until it has answered for these amounts Save waits; if it
  // can't be asked (offline), the save itself is checked by the server.
  // Asked once typing pauses (re-review n3). Each answer is kept under the amounts it is for, so a
  // late answer to older amounts never stands for what is typed now; Save also waits for the pause.
  const typed = rows.map((r) => r.amount);
  const asked = useSettled(typed, TALLY_PAUSE_MS);
  const settled = asked.length === typed.length && asked.every((a, i) => a === typed[i]);
  const tally = useSplitTally(q.txn_id, asked);
  const t = tally.isError || tally.isPlaceholderData || !settled ? undefined : tally.data;
  const adds = tally.isError || (t !== undefined && t.problem === null && t.left_paise === 0);
  const shown = tally.isError ? undefined : tally.data;
  const words = !shown
    ? `Must add up to ${inr(due)}`
    : shown.problem
      ? shown.problem
      : shown.left_paise === 0
        ? `Adds up to ${inr(shown.due_paise)}`
        : shown.left_paise > 0
          ? `${inr(shown.left_paise)} still to place`
          : `${inr(-shown.left_paise)} too much`;
  return (
    <div className="flex flex-col gap-2">
      {rows.map((r, i) => {
        const n = i + 1;
        const names = potOf(r.pot)?.options ?? [];
        return (
          <div key={i} className="flex flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center">
            <Select aria-label={`What part ${n} was`} value={r.pot} onChange={(e) => set(i, { pot: e.target.value as PickerPot, pick: firstPick(potOf(e.target.value as PickerPot)) })} className="sm:max-w-[16rem]">
              {pots.map((p) => (
                <option key={p.pot} value={p.pot}>
                  {p.label}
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
        <button type="button" className={`${pillClass} min-h-11`} onClick={() => setRows([...rows, fresh()])}>
          Add a part
        </button>
        <button
          type="button"
          className={`${pillClass} min-h-11`}
          disabled={pending || !valid || !adds}
          onClick={() => onSave(parts.filter((p): p is AnswerPartIn => p !== null))}
        >
          Save the split
        </button>
        <span aria-live="polite" className="font-mono text-label-sm tabular-nums text-muted-foreground">
          {words}
        </span>
      </div>
    </div>
  );
}

function Answered({ q }: { q: QuestionView }) {
  const clear = useClearAnswer();
  const said = q.said.map((p) => `${p.words} ${inr(p.amount_paise)}`).join(", ");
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
