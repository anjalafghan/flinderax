import { useState } from "react";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import type { EnvelopeOut, MoveRow, QuestionView, TakeBackOut, Term } from "@/services/generated";
import { useMoves, useQuestions } from "../api";
import { HowLine } from "../HowLine";
import { inr } from "../format";
import { AffordSheet } from "./AffordSheet";
import { EnvelopeRow } from "./EnvelopeRow";
import { TakeBackSheet } from "./TakeBackSheet";
import { useCancelTakeBack, useMovedBack, useOrder, useWants } from "./api";

/** A how term as a line: the first as it is, the rest signed ("−₹16,000", "+₹2,000"). */
function signed(t: Term, i: number): string {
  if (i === 0) return inr(t.paise);
  return t.paise < 0 ? `−${inr(-t.paise)}` : `+${inr(t.paise)}`;
}

/** The ids in list order with `id` moved to `to` (an index in that order). */
function reordered(envelopes: EnvelopeOut[], id: string, to: number): string[] {
  const ids = envelopes.map((e) => e.id).filter((x) => x !== id);
  ids.splice(Math.max(0, Math.min(to, ids.length)), 0, id);
  return ids;
}

/**
 * The month's wants: the allowance, what Dates, the envelopes and wants paid as fixed payments
 * take, what came back from envelopes, and the personal money left; every line is a term of the
 * server's own sum, so they add up on the page. Then the envelopes in order and the take backs.
 */
export function Wants() {
  const wants = useWants();
  const order = useOrder();
  const [takeBack, setTakeBack] = useState<EnvelopeOut | null>(null);
  const [affording, setAffording] = useState(false);
  const w = wants.data;
  if (wants.error)
    return (
      <Panel role="alert" className="text-body-md text-accent-red">
        The wants didn't load: {wants.error.message}
      </Panel>
    );
  if (!w) return null;
  const envelopes = [...w.envelopes].sort((a, b) => a.position - b.position);
  const move = (id: string, to: number) => order.submit({ goal_ids: reordered(envelopes, id, to) });
  return (
    <section aria-labelledby="wants-h" className="flex flex-col gap-3">
      <SectionHead id="wants-h" title="Wants" note="part of the budget" />
      <Panel className="flex flex-col gap-3">
        <ul aria-label="This month's wants" className="m-0 flex list-none flex-col gap-1.5 p-0">
          {w.personal.how.terms.map((t, i) => (
            <li key={t.label} className="flex items-baseline justify-between gap-3 text-body-md">
              <span className="text-muted-foreground">{t.label}</span>
              <span className="font-mono tabular-nums text-foreground">{signed(t, i)}</span>
            </li>
          ))}
          <li className="flex items-baseline justify-between gap-3 border-t border-separator pt-1.5 text-body-md">
            <span className="font-semibold text-foreground">{w.personal.how.result_label}</span>
            <span className="font-mono font-semibold tabular-nums text-foreground">{inr(w.personal.paise)}</span>
          </li>
        </ul>
        <HowLine how={w.personal.how} />
        <p className="m-0 text-body-sm text-muted-foreground">Envelope money is kept for its want, in savings, until you take it back.</p>
        <div>
          <button type="button" className={pillClass} onClick={() => setAffording(true)}>
            Can I afford…?
          </button>
        </div>
      </Panel>
      {envelopes.length > 0 && (
        <ul aria-label="Envelopes" className="m-0 grid list-none gap-3 p-0 md:grid-cols-2">
          {envelopes.map((e, i) => (
            <EnvelopeRow
              key={e.id}
              envelope={e}
              first={i === 0}
              last={i === envelopes.length - 1}
              pending={order.isPending}
              onMove={(by) => move(e.id, i + by)}
              onDropOn={(dragged) => move(dragged, envelopes.findIndex((x) => x.id === e.id))}
              onTakeBack={() => setTakeBack(e)}
            />
          ))}
        </ul>
      )}
      {order.error && <p className="m-0 text-body-sm text-accent-red">{order.error.message}</p>}
      <TakeBacks takeBacks={w.take_backs} />
      {takeBack && <TakeBackSheet envelope={takeBack} onClose={() => setTakeBack(null)} />}
      {affording && <AffordSheet wants={w} onClose={() => setAffording(false)} />}
    </section>
  );
}

function TakeBacks({ takeBacks }: { takeBacks: TakeBackOut[] }) {
  const moves = useMoves();
  const questions = useQuestions();
  if (takeBacks.length === 0) return null;
  return (
    <ul aria-label="Taken back" className="m-0 flex list-none flex-col gap-3 p-0">
      {takeBacks.map((t) => (
        <TakeBackRow key={t.id} t={t} moves={moves.data} questions={questions.data} />
      ))}
    </ul>
  );
}

const DAY = 86_400_000;
const dayOf = (ymd: string) => Date.parse(`${ymd}T00:00:00Z`);

/**
 * A moved take back the bank can't show because the Kotak debit it would be was answered as
 * something else (S3-R19 holds that answer): that question, if there is one within the three days
 * the bank's rows are matched over. The answer and the tap disagree; one of them is wrong.
 */
function disagreement(t: TakeBackOut, moves: MoveRow[] | undefined, questions: QuestionView[] | undefined): QuestionView | null {
  if (!t.moved_on) return null;
  const tap = (moves ?? []).find((m) => m.key === t.id && m.source === "tap");
  if (!tap || tap.unseen_paise <= 0) return null;
  const on = dayOf(t.moved_on);
  return (
    (questions ?? []).find(
      (q) =>
        q.account_id === tap.from_account_id &&
        Math.abs(dayOf(q.on) - on) <= 3 * DAY &&
        q.parts.some((p) => p.kind !== "moved_to_spending"),
    ) ?? null
  );
}

function TakeBackRow({ t, moves, questions }: { t: TakeBackOut; moves: MoveRow[] | undefined; questions: QuestionView[] | undefined }) {
  const moved = useMovedBack();
  const cancel = useCancelTakeBack();
  const odd = disagreement(t, moves, questions);
  return (
    <Panel as="li" aria-label={`Take back from ${t.name}`} className="flex flex-col gap-2">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <p className="m-0 text-body-md text-foreground">{t.text}</p>
        <span className="font-mono text-label-sm tabular-nums text-muted-foreground">{t.reason === "pause" ? `paused ${t.name}` : t.reason === "bought" ? `bought ${t.name}` : `from ${t.name}`}</span>
      </div>
      {t.moved_on === null ? (
        <>
          <p className="m-0 text-body-sm text-muted-foreground">Once the money is in your spending account, tap I moved it. If the bank's text came first, its question goes when you do.</p>
          <div className="flex flex-wrap gap-2">
            <button type="button" className={pillClass} disabled={moved.isPending} onClick={() => moved.submit({ take_back_id: t.id })}>
              I moved it
            </button>
            <button type="button" className={pillClass} disabled={cancel.isPending} onClick={() => cancel.submit({ take_back_id: t.id })}>
              Cancel
            </button>
          </div>
        </>
      ) : (
        odd && (
          <p className="m-0 text-body-sm text-foreground">
            Your answer to "{odd.text}" and this tap disagree: the answer says it wasn't money moved to your spending account, so the bank can't show this move.{" "}
            <a href={`#question-${odd.txn_id}`} className="underline">
              Fix it in What was it?
            </a>
          </p>
        )
      )}
      {[moved, cancel].map((w, i) => w.error && <p key={i} className="m-0 text-body-sm text-accent-red">{w.error.message}</p>)}
    </Panel>
  );
}
