import { useQuery } from "@tanstack/react-query";
import { useState, type ReactNode } from "react";
import { useLocation } from "react-router-dom";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { habitKey } from "@/me/habitApi";
import api from "@/services/api";
import type { Plan } from "@/services/generated";
import { cn } from "@/utils/cn";
import { DateGroupAsk, DoneLine, type Linked } from "./DateGroups";
import { DuplicateAsk } from "./Duplicates";
import { CardPaymentAsk } from "./CardPayment";
import { MoneyInAsk } from "./MoneyIn";
import { Question } from "./Questions";
import { useClearAnswer, useClearCardPayment, useDateGroups, useDuplicates, useQuestions, useWrite } from "./api";
import { UnreadAsk } from "./daily/UnreadTexts";
import { useUnread } from "./daily/api";
import { shortDate } from "./format";
import { useScrollToHashOnce } from "./scrollToHash";

type PendingDate = { id: number; day: string; title: string; sealed: boolean };
const pendingKey = ["dates", "pending"] as const;
/** Kept dates whose day has passed and nobody has said happened. Without Dates it is refused: none. */
const usePendingDates = () => useQuery({ queryKey: pendingKey, queryFn: () => api.get<PendingDate[]>("/api/dates/pending-happened").then((r) => r.data), retry: false });

/** "Did it happen?" for one kept date: yes counts it, no cancels it. */
function HappenedAsk({ d }: { d: PendingDate }) {
  const answer = useWrite<{ happened: "0" | "1" }>(`/api/dates/history/${d.id}/happened`, [pendingKey, ["joy"], habitKey]);
  return (
    <Panel as="article" className="surface-enter flex flex-col gap-3">
      <p className="m-0 text-body-md font-semibold text-foreground">
        {d.title}, {shortDate(d.day)}. Did it happen?
      </p>
      <div className="flex flex-wrap gap-2">
        <button type="button" className={cn(pillClass, "min-h-11")} disabled={answer.isPending} onClick={() => answer.submit({ happened: "1" })}>
          Yes, we went
        </button>
        <button type="button" className={cn(pillClass, "min-h-11")} disabled={answer.isPending} onClick={() => answer.submit({ happened: "0" })}>
          It didn't happen
        </button>
      </div>
      {answer.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {answer.error.message}
        </p>
      )}
    </Panel>
  );
}

/** One thing waiting. `anchor` is what a link to its kind ends in (`/money#questions`). */
type Item = { key: string; anchor: string; ask: ReactNode };

/**
 * Everything that waits for an answer, one at a time: which card a bill paid was for, money that came in or left unexplained, things
 * entered twice, dates to confirm, payments that may be one date, texts joy couldn't read. An answered
 * one makes way for the next; "Later" puts one at the back. Gone when nothing waits.
 */
export function ToReview({ plan }: { plan: Pick<Plan, "money_in"> & Partial<Pick<Plan, "card_payments">> }) {
  const questions = useQuestions();
  const duplicates = useDuplicates();
  const pending = usePendingDates();
  const groups = useDateGroups();
  const unread = useUnread();
  // The Undo on a toast outlives the question it is about, so it is held here.
  const clear = useClearAnswer();
  const clearCard = useClearCardPayment();
  const [linked, setLinked] = useState<Linked | null>(null);
  /** Put off until the rest is done, oldest first. */
  const [later, setLater] = useState<string[]>([]);
  const { hash } = useLocation();

  const all: Item[] = [
    ...(plan.card_payments ?? []).map((q) => ({
      key: `c:${q.txn_id}`,
      anchor: "card-payments",
      ask: <CardPaymentAsk q={q} onUndo={() => clearCard.submit({ txn_id: q.txn_id })} />,
    })),
    ...(plan.money_in ?? []).map((q) => ({ key: `in:${q.id}`, anchor: "money-in", ask: <MoneyInAsk q={q} /> })),
    ...(questions.data ?? [])
      .filter((q) => q.due_paise > 0)
      .map((q) => ({ key: `q:${q.txn_id}`, anchor: "questions", ask: <Question q={q} onUndo={() => clear.submit({ txn_id: q.txn_id })} /> })),
    ...(duplicates.data ?? []).map((d) => ({ key: `d:${d.key}`, anchor: "duplicates", ask: <DuplicateAsk d={d} /> })),
    ...(pending.data ?? []).filter((d) => !d.sealed).map((d) => ({ key: `h:${d.id}`, anchor: "happened", ask: <HappenedAsk d={d} /> })),
    ...(groups.data?.groups ?? []).map((g) => ({
      key: `g:${g.first_day}:${g.rows.map((r) => r.txn_id).join(",")}`,
      anchor: "date-groups",
      ask: <DateGroupAsk g={g} onDone={setLinked} />,
    })),
    ...(unread.data?.items ?? []).map((i) => ({ key: `t:${i.alert_id}`, anchor: "texts", ask: <UnreadAsk item={i} /> })),
  ];
  // What a link asked for first, then the usual order, then what was put off.
  const rank = (i: Item) => (later.includes(i.key) ? 2 + later.indexOf(i.key) : `#${i.anchor}` === hash ? 0 : 1);
  const now = [...all].sort((a, b) => rank(a) - rank(b))[0];
  useScrollToHashOnce(all.some((i) => `#${i.anchor}` === hash) ? "#review" : "", [now?.key]);

  if (questions.error)
    return (
      <Panel role="alert" className="text-body-md text-accent-red">
        The questions didn't load: {questions.error.message}
      </Panel>
    );
  if (!now && !linked) return null;
  return (
    <section id="review" aria-labelledby="review-h" className="flex scroll-mt-24 flex-col gap-3">
      <SectionHead id="review-h" title="To review" note={all.length > 0 ? `${all.length} to answer` : "All answered"} />
      {linked && <DoneLine done={linked} />}
      {now && <div key={now.key}>{now.ask}</div>}
      {all.length > 1 && now && (
        <button type="button" className={cn(pillClass, "min-h-11 self-start")} onClick={() => setLater([...later.filter((k) => k !== now.key), now.key])}>
          Later, show the next one
        </button>
      )}
    </section>
  );
}
