import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { toast } from "@/components/ui/toast";
import type { MoneyInOut, Plan } from "@/services/generated";
import { useMoneyIn } from "./api";

/** Money that came into the spending account: "₹31,000 came into HDFC on 18 Dec. What was it?" (S7-T13). */
export function MoneyIn({ plan }: { plan: Plan }) {
  if (plan.money_in.length === 0) return null;
  return (
    <section id="money-in" aria-labelledby="money-in-h" className="flex flex-col gap-3 scroll-mt-24">
      <SectionHead id="money-in-h" title="Money in" note={`${plan.money_in.length} to answer`} />
      {plan.money_in.map((q) => (
        <Ask key={q.id} q={q} />
      ))}
    </section>
  );
}

function Ask({ q }: { q: MoneyInOut }) {
  const answer = useMoneyIn();
  const send = (a: "save" | "spend", said: string) => answer.submit({ id: q.id, answer: a }, () => toast(said));
  return (
    <Panel as="article" id={`money-in-${q.id}`} className="surface-enter flex flex-col gap-3">
      <p className="m-0 text-body-md">{q.text}</p>
      <div className="flex flex-wrap gap-2">
        <button type="button" className={`${pillClass} min-h-11`} disabled={answer.isPending} onClick={() => send("save", "Saved: it moves to savings")}>
          Save it
        </button>
        <button type="button" className={`${pillClass} min-h-11`} disabled={answer.isPending} onClick={() => send("spend", "Yours to spend this pay period")}>
          Spend it
        </button>
      </div>
      {answer.error && <p className="m-0 text-body-sm text-accent-red">{answer.error.message}</p>}
    </Panel>
  );
}
