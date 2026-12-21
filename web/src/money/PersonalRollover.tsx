import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Panel, pillClass } from "@/components/ui/panel";
import { Input } from "@/components/ui/input";
import api from "@/services/api";
import type { RolloverChoice, RolloverOffer } from "@/services/generated";
import { moneyKeys, useWrite } from "./api";
import { inr } from "./format";

const path = "/api/money/rollover";

export function PersonalRollover() {
  const [custom, setCustom] = useState("");
  const { data: offer, error } = useQuery({
    queryKey: [...moneyKeys.plan, "personal-rollover"],
    queryFn: () => api.get<RolloverOffer | null>(path).then((r) => r.data),
  });
  const write = useWrite<RolloverChoice>(path);
  if (error) return <p role="alert">Couldn’t check last month’s leftover.</p>;
  if (!offer || !offer.month) return null;
  const choose = (keep: string) => write.submit({ keep, expected: offer }, () => setCustom(""));
  const action = (name: string, value: string) => (
    <button type="button" className={pillClass} disabled={write.isPending} onClick={() => choose(value)}>{name}</button>
  );
  return (
    <Panel className="flex flex-col gap-3">
      <strong>Myself · Last month’s leftover</strong>
      {offer.kept_paise !== null ? (
        <>
          <p>{inr(offer.kept_paise)} kept for spending · {inr(offer.saved_paise ?? 0)} assigned to savings</p>
          {action("Undo split", "undo")}
        </>
      ) : (
        <>
          <p>Last month’s tracked allowance has {inr(offer.prior_left_paise)} left. After current commitments, {inr(offer.backed_paise)} is available to split.</p>
          {offer.backed_paise > 0 ? (
            <>
              <p>Savings join your next transfer. No money moves at the bank here.</p>
              <div className="flex flex-wrap gap-2">
                {action("Keep all", "keep")}
                {action("Split equally", "half")}
                {action("Save all", "save")}
              </div>
              <label>Custom amount to keep (₹)
                <Input inputMode="decimal" value={custom} onChange={(e) => setCustom(e.target.value)} />
              </label>
              {custom.trim() && <button type="button" className={pillClass} disabled={write.isPending || !/^\d+(\.\d{1,2})?$/.test(custom.trim())}
                onClick={() => choose(custom.trim())}>Keep this amount and save the rest</button>}
            </>
          ) : <p>Review pending transactions and cash coverage before assigning this money.</p>}
        </>
      )}
      {write.error && <p role="alert">{write.error.message}</p>}
    </Panel>
  );
}
