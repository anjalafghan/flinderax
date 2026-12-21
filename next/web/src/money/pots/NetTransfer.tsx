import { Link } from "react-router-dom";
import type { DateTransfer } from "@/services/generated";
import { inr } from "../format";

export function NetTransfer({ net, review = true }: { net: DateTransfer; review?: boolean }) {
  const reverse = net.net_paise < 0;
  const cards = net.gap_paise + net.short_paise - net.net_paise;
  return (
    <div className="net-route">
      <small>{cards > 0 ? "After setting aside card money" : "Dates top-up"} · Preview</small>
      <b>{net.net_paise === 0 ? "No bank transfer needed" : inr(Math.abs(net.net_paise))}</b>
      {net.net_paise !== 0 && (
        <span>
          {reverse ? net.spending : net.reserve} → {reverse ? net.reserve : net.spending}
        </span>
      )}
      {cards > 0 && (
        <>
          <p>First, keep {inr(net.keep_for_cards_paise)} in {net.reserve} for cards.</p>
          <details>
            <summary className="min-h-11 cursor-pointer py-3">How it adds up</summary>
            <p>Dates · {inr(net.gap_paise)}</p>
            {net.short_paise > 0 && <p>Account shortfall · {inr(net.short_paise)}</p>}
            <p>Card money · −{inr(cards)}</p>
          </details>
        </>
      )}
      {net.net_paise !== 0 && <p>Check balances first. A matching bank text or statement records the transfer.</p>}
      {review && <Link to={cards ? "/money#transfers" : "/money/accounts"}>Review {cards ? "card money" : "balances"} ↗</Link>}
    </div>
  );
}
