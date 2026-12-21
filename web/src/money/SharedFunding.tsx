import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { ChevronDown } from "lucide-react";
import { Panel, pillClass } from "@/components/ui/panel";
import api from "@/services/api";
import type { Decision, Funding } from "@/services/generated";
import { moneyKeys, useWrite } from "./api";
import { inr, monthAndYear } from "./format";

const path = "/api/money/funding";

export function SharedFunding() {
  const { data: f, error } = useQuery({
    queryKey: [...moneyKeys.plan, "funding"],
    queryFn: () => api.get<Funding | null>(path).then((r) => r.data),
  });
  const write = useWrite<Decision>(path, [["joy"]]);
  const [review, setReview] = useState<Funding | null>(null);
  if (error) return <p role="alert">Couldn’t check the shared contribution. Refresh before spending.</p>;
  if (!f) return null;
  const amount = inr(f.amount_paise);
  const fronting = review === f;
  const choose = (decision: string) => write.submit({ expected: f, decision }, () => setReview(null));
  const received = f.state === "received";
  const balance = f.available_paise < 0 ? `${inr(-f.available_paise)} over budget` : `${inr(f.available_paise)} left`;
  return (
    <Panel className="flex flex-col gap-2 text-body-md">
      <div className="flex flex-wrap items-baseline justify-between gap-x-2">
        <h2 className="text-card-title">Dates · {monthAndYear(f.month)}</h2>
        <strong className="tabular-nums">{balance}</strong>
      </div>
      {received ? (
        <details className="group">
          <summary className="flex min-h-11 cursor-pointer list-none items-center justify-between gap-2 [&::-webkit-details-marker]:hidden">
            <span className="text-accent-emerald">✓ {amount} received</span>
            <span className="flex items-center gap-1 text-body-sm">Change <ChevronDown size={16} aria-hidden className="group-open:rotate-180" /></span>
          </summary>
          <p className="mb-2">Remove {amount} from the Dates budget until it arrives? Bank records stay unchanged.</p>
          <button type="button" className={pillClass} disabled={write.isPending} onClick={() => choose("waiting")}>Mark as waiting</button>
        </details>
      ) : (
        <>
          {f.state === "waiting" && <p>Waiting for {amount}. It’s excluded from Dates for now.</p>}
          {f.state === "fronted" && <p>You used {amount} from Myself. Confirm receipt to put it back.</p>}
          {fronting && <p>Use {amount} of your personal budget until the contribution arrives?</p>}
          <p className="text-body-sm text-muted-foreground">Budget only. Record bank transfers separately.</p>
          <div className="flex flex-wrap gap-2">
            {!fronting && <button type="button" className={pillClass} disabled={write.isPending} onClick={() => choose("received")}>I received {amount}</button>}
            {f.can_front && (
              <button type="button" className={pillClass} disabled={write.isPending} onClick={() => fronting ? choose("fronted") : setReview(f)}>
                {fronting ? `Confirm using ${amount}` : "Use my budget"}
              </button>
            )}
            {fronting && <button type="button" className={pillClass} onClick={() => setReview(null)}>Cancel</button>}
            {f.state === "fronted" && <button type="button" className={pillClass} disabled={write.isPending} onClick={() => choose("waiting")}>Undo advance</button>}
          </div>
          {f.state === "waiting" && !f.can_front && <p>You need {amount} in both Myself and Safe to spend to cover it yourself.</p>}
        </>
      )}
      {write.error && <p role="alert">{write.error.message}</p>}
    </Panel>
  );
}
