import { useState } from "react";
import { Link } from "react-router-dom";
import { Utensils } from "lucide-react";
import type { Plan } from "@/services/generated";
import { inr } from "../format";

function paise(text: string) {
  if (text === "") return 0;
  if (!/^\d{1,8}(\.\d{1,2})?$/.test(text)) return null;
  const [whole, rest = ""] = text.split(".");
  return Number(whole) * 100 + Number(rest.padEnd(2, "0"));
}

export function DateCheck({ plan }: { plan: Plan }) {
  const [meal, setMeal] = useState("");
  const [ride, setRide] = useState("");
  const dates = plan.spending.dates;
  if (!dates || !plan.pots.dates) return null;
  const a = paise(meal),
    b = paise(ride);
  const cost = a === null || b === null ? null : a + b;
  const remaining = dates.left_paise;
  const ready = Math.max(0, plan.pots.dates.left_paise);
  const short = Math.max(0, (cost || remaining) - ready);
  const bank = plan.accounts.find((x) => x.role === "spending");
  const reserve = plan.accounts.find((x) => x.account_id === plan.pots.savings.account_id);
  const reserveRoom = reserve && !reserve.gap && reserve.free.paise >= short;
  const cardHold = plan.in_hand?.held.find((h) => h.kind === "cards")?.paise ?? 0;
  const commitments = plan.dates_pot?.planned_paise ?? 0;
  return (
    <section className="joy-block date-check">
      <h2>
        <Utensils size={17} /> Check a date <span>Preview only</span>
      </h2>
      <div className="check-inputs">
        <label>
          Outing · ₹<input inputMode="decimal" placeholder="0" value={meal} onChange={(e) => setMeal(e.target.value.trim())} />
        </label>
        <label>
          Travel · ₹<input inputMode="decimal" placeholder="0" value={ride} onChange={(e) => setRide(e.target.value.trim())} />
        </label>
      </div>
      <div aria-live="polite">
        {cost === null ? (
          <p className="concern">Enter rupees with up to two decimal places.</p>
        ) : remaining < 0 ? (
          <p className="concern">Dates is already {inr(-remaining)} over budget.</p>
        ) : cost > remaining ? (
          <p className="concern">
            {inr(cost)} is {inr(cost - remaining)} over the shared budget. Myself stays separate.
          </p>
        ) : (
          <>
            {cost > 0 && (
              <p>
                <b>{inr(cost)} total</b> · {inr(remaining - cost)} would remain in Dates.
              </p>
            )}
            {short > 0 ? (
              <div className="check-gap">
                <b>
                  {inr(short)} more needed {cost ? "for this plan" : "to fund all of Dates"}
                </b>
                <p>
                  {inr(ready)} ready after holds.{" "}
                  {bank && reserve && reserveRoom && plan.cash.free >= 0 ? (
                    <>
                      Review {reserve.name} → {bank.name} for {inr(short)}. Check other commitments first.
                    </>
                  ) : (
                    "Review cash and commitments before spending."
                  )}
                </p>
                {cardHold > 0 && (
                  <p>
                    This gap assumes {inr(cardHold)} stays set aside for cards. <Link to="/money#transfers">Review transfers ↗</Link>
                  </p>
                )}
                <Link to="/money/accounts">Review balances ↗</Link>
              </div>
            ) : (
              cost > 0 && <p className="positive">Within the shared budget and available cash.</p>
            )}
          </>
        )}
        {commitments > 0 && (
          <p>
            Planned outings total {inr(commitments)}. Check for overlap in <Link to="/joy/kept">Dates</Link>.
          </p>
        )}
      </div>
    </section>
  );
}
