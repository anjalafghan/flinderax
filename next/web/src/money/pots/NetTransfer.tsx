import { Link } from "react-router-dom";
import type { DateTransfer } from "@/services/generated";
import { inr } from "../format";

export function NetTransfer({ net, review = true }: { net: DateTransfer; review?: boolean }) {
  const reverse = net.net_paise < 0;
  const cards = net.gap_paise + net.short_paise - net.net_paise;
  return (
    <div className="net-route">
      <small>{cards > 0 ? "One net transfer" : "Dates top-up"} · Bank preview</small>
      <b>{net.net_paise === 0 ? "No bank transfer needed" : inr(Math.abs(net.net_paise))}</b>
      {net.net_paise !== 0 && (
        <span>
          {reverse ? net.spending : net.reserve} → {reverse ? net.reserve : net.spending}
        </span>
      )}
      {cards > 0 && (
        <>
          <p>
            {inr(net.gap_paise)} for Dates {net.short_paise > 0 && <>+ {inr(net.short_paise)} short after holds </>}− {inr(cards)} for cards = {inr(net.net_paise)} toward {net.spending}.
          </p>
          <p>
            Keep {inr(net.keep_for_cards_paise)} in {net.reserve} for cards. Confirm coverage first, then move only the remaining difference.
          </p>
        </>
      )}
      <p>Check both bank balances before moving money. A matching bank text or statement will record the transfer.</p>
      {review && <Link to={cards ? "/money#transfers" : "/money/accounts"}>Review {cards ? "coverage" : "balances"} ↗</Link>}
    </div>
  );
}
