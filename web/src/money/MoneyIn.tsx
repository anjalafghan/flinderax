import { Panel, pillClass } from "@/components/ui/panel";
import { toast } from "@/components/ui/toast";
import type { MoneyInOut } from "@/services/generated";
import { useMoneyIn } from "./api";

/** Money that came into the spending account: "₹31,000 came into HDFC on 18 Dec. What was it?" (S7-T13). */
export function MoneyInAsk({ q }: { q: MoneyInOut }) {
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
