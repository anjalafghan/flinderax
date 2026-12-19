import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Panel, pillClass } from "@/components/ui/panel";
import api from "@/services/api";
import type { Decision, Funding } from "@/services/generated";
import { moneyKeys, useWrite } from "./api";
import { inr } from "./format";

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
  return (
    <Panel className="flex flex-col gap-3">
      <strong>Dates · {inr(f.available_paise)} left for {f.month}</strong>
      <p>
        {f.state === "waiting" && `Waiting for ${amount}. This is excluded from what you can spend together.`}
        {f.state === "fronted" && `You fronted ${amount}. Confirm receipt to return it to Myself.`}
        {f.state === "received" && `${amount} confirmed received.`} These choices only adjust the budget. Record bank activity separately.
      </p>
      {fronting && <p>Use {amount} of your own personal allowance until the contribution arrives?</p>}
      <div className="flex flex-wrap gap-2">
        {f.can_front && (
          <button className={pillClass} disabled={write.isPending} onClick={() => fronting ? choose("fronted") : setReview(f)}>
            {fronting ? `Confirm using ${amount}` : "Front from Myself"}
          </button>
        )}
        {fronting && <button className={pillClass} onClick={() => setReview(null)}>Cancel</button>}
        {!fronting && f.state !== "received" && <button className={pillClass} disabled={write.isPending} onClick={() => choose("received")}>I received {amount}</button>}
        {f.state !== "waiting" && <button className={pillClass} disabled={write.isPending} onClick={() => choose("waiting")}>Return to waiting</button>}
      </div>
      {f.state === "waiting" && !f.can_front && <p>Fronting needs {amount} available in both Myself and safe to spend.</p>}
      {write.error && <p role="alert">{write.error.message}</p>}
    </Panel>
  );
}
