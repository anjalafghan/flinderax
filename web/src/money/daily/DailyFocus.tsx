import { useQueryClient } from "@tanstack/react-query";
import { ArrowRight } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";
import { paiseToInput } from "@/utils/money";
import { MoneyInput } from "@/components/ui/money-input";
import { toast } from "@/components/ui/toast";
import { useOffline } from "@/hooks/useOffline";
import type { EnvelopeOut, Plan, ReserveOffer } from "@/services/generated";
import { inr, shortDate } from "../format";
import { Sheet } from "@/components/ui/sheet";
import { TakeBackSheet } from "../wants/TakeBackSheet";
import { undoMoves, useCover } from "./api";

const primary =
  "inline-flex min-h-11 items-center justify-center gap-2 rounded-pill bg-foreground px-4 py-2 text-body-sm font-semibold text-background disabled:opacity-50";
const option = "flex min-h-11 items-center justify-between gap-3 border-t border-separator text-left text-body-sm font-semibold";

/** Keep the reviewed bill and amount fixed even when the live plan refreshes. */
function CoverSheet({ offer, close }: { offer: ReserveOffer; close: () => void }) {
  const qc = useQueryClient();
  const cover = useCover();
  const saved = useOffline();
  const offline = saved !== null;
  const [amount, edit] = useState<string | null>(null);
  const confirm = () =>
    cover.submit(
      { offer, amount },
      ({ move_id }) => {
        close();
        toast.success(`Money set aside for ${offer.card}. The bill still needs paying.`, {
          action: {
            label: "Undo",
            onClick: () => {
              void undoMoves(qc, [move_id]).then(
                () => toast.success("Set-aside undone"),
                (e: Error) => toast.error(e.message)
              );
            },
          },
        });
      },
      (e) => toast.error(e.message)
    );
  return (
    <Sheet title={`Set aside money for ${offer.card}`} onClose={close}>
      <p className="text-body-md">
        You can use up to <strong>{inr(offer.max_paise)}</strong> of unassigned savings in {offer.reserve}. Your savings floor and planned
        set-asides stay intact.
      </p>
      {amount === null ? (
        <button type="button" className={option} onClick={() => edit(paiseToInput(offer.max_paise))}>
          Use a smaller amount
        </button>
      ) : (
        <label className="flex flex-col gap-2 text-body-sm">
          Amount in rupees
          <MoneyInput value={amount} onChange={(e) => edit(e.target.value)} />
        </label>
      )}
      <p className="text-body-sm text-muted-foreground">
        This reserves the money in Joy. Your bank balance and personal allowance stay the same. Pay the bill in your bank as usual.
      </p>
      {saved && <p>{saved.updating ? "Slow connection: getting the latest numbers first." : "Reconnect to confirm."}</p>}
      {cover.error && (
        <p role="alert" className="text-accent-red">
          {cover.error.message}
        </p>
      )}
      <button type="button" className={primary} disabled={offline || cover.isPending || amount?.trim() === ""} onClick={confirm}>
        {cover.isPending ? "Setting aside…" : amount === null ? `Set aside ${inr(offer.max_paise)}` : "Set aside this amount"}
      </button>
    </Sheet>
  );
}

function Route({ to, children }: { to: string; children: React.ReactNode }) {
  return (
    <Link className={primary} to={to}>
      {children}
      <ArrowRight aria-hidden size={16} />
    </Link>
  );
}

/** One decision, with alternatives behind a disclosure. No extra task for a funded overrun. */
export function DailyFocus({ plan }: { plan: Plan }) {
  const [review, setReview] = useState<ReserveOffer | null>(null);
  const [envelope, select] = useState<EnvelopeOut | null>(null);
  const d = plan.daily;
  if (!d) return null;
  const { personal_over_paise: over, dates_over_paise: datesOver, card_gap_paise: gap, other_gap_paise: other, cards_paise: cards, offer } = d;
  const banks = plan.accounts.filter((a) => a.role === "spending");
  const source = banks.length === 1 ? banks[0]!.name : "Your spending accounts";
  const envelopes = plan.wants?.envelopes?.filter((e) => e.funded_paise > 0) ?? [];
  const fixed = plan.actions.find((a) => a.fixed_top_up)?.fixed_top_up;
  const pending = plan.actions.find((a) => a.ledger?.kind === "take_back")?.ledger;
  const transfer = plan.actions.some((a) => a.ledger?.kind === "card_bill");
  const datesGap = plan.pots.dates?.held_back_paise ?? 0;
  const need = gap || other || over;
  const short = gap > 0 || other > 0;
  // Lowest priority first. A preview never touches an envelope.
  const fallback = envelopes.at(-1);
  function next() {
    if (fixed) return <Route to="/money#transfers">Check fixed payments before {shortDate(fixed.before)}</Route>;
    if (pending) {
      const home = plan.accounts.find((a) => a.account_id === pending.to_account_id)?.name ?? "your spending account";
      return <Route to="/money#transfers">Move {inr(pending.amount_paise)} to {home}</Route>;
    }
    if (offer)
      return (
        <button className={primary} type="button" onClick={() => setReview(offer)}>
          Review {inr(offer.max_paise)} from {offer.reserve}
        </button>
      );
    if (plan.money_in?.length && need) return <Route to="/money#money-in">Check money that came in</Route>;
    if (short && fallback)
      return (
        <button className={primary} type="button" onClick={() => select(fallback)}>
          Preview using {fallback.name}
        </button>
      );
    if (gap && transfer) return <Route to="/money#transfers">Check card money</Route>;
    if (short) return <Route to="/money/accounts">Review balances</Route>;
    if (transfer) return <Route to="/money#transfers">Set aside {inr(cards)} for cards</Route>;
    if (datesOver) return <Route to="/joy/kept">Review Dates</Route>;
    return null;
  }
  const title = over
    ? `You’re ${inr(over)} over your personal budget`
    : datesOver
    ? `Dates is ${inr(datesOver)} over budget`
    : gap
    ? `${inr(gap)} short for cards`
    : fixed
    ? `${inr(fixed.amount_paise)} short for fixed payments`
    : datesGap && !plan.in_hand.short_paise
    ? `${inr(datesGap)} still needed for Dates`
    : `${inr(other)} short after bills and set-asides`;
  return (
    <section aria-label="Your spending update" className="flex min-w-0 flex-col gap-2 rounded-input bg-raised p-4 text-body-md">
      <h2 className={short ? "text-card-title text-accent-red" : "text-card-title"} aria-live="polite">
        {title}
      </h2>
      {over > 0 && datesOver > 0 && <p>Dates is also {inr(datesOver)} over its own budget.</p>}
      {gap > 0 && (
        <>
          <p>
            {source} can cover <strong>{inr(d.ready_paise)}</strong> of {inr(cards)} for cards after other commitments.
          </p>
          {(over > 0 || datesOver > 0) && gap !== over && <p className="font-semibold">{inr(gap)} still needed for cards.</p>}
        </>
      )}
      {other > 0 && (gap > 0 || over > 0 || datesOver > 0) && (
        <p>{datesGap === other ? `That leaves Dates ${inr(other)} short.` : `${inr(other)} still needed for other commitments.`}</p>
      )}
      {short && over > 0 && <p>Your allowance starts again on {shortDate(plan.period.until)}.</p>}
      {!short && over > 0 && (
        <p>
          {cards > 0 ? "There’s enough cash to cover the card. " : "No more cash needed for this. "}Your personal budget resets on{" "}
          {shortDate(plan.period.until)}.
        </p>
      )}
      {short && !fixed && !pending && !offer && !fallback && !plan.money_in?.length && (
        <p className="text-body-sm">Joy will update the gap when you record a refund or new money.</p>
      )}
      {next()}
      <details className="group">
        <summary className="flex min-h-11 cursor-pointer items-center justify-between text-body-sm font-semibold">
          Other options{" "}
          <span aria-hidden className="group-open:rotate-45">
            +
          </span>
        </summary>
        <div className="flex flex-col">
          {!pending &&
            need > 0 &&
            envelopes.map((e) => (
              <button key={e.id} type="button" className={option} onClick={() => select(e)}>
                Preview using {e.name}
                <span>{inr(e.funded_paise)} in it</span>
              </button>
            ))}
          <Link className={option} to="/money/transactions">
            Check purchases and refunds →
          </Link>
          {cards > 0 && (
            <Link className={option} to="/money#payment-check">
              Compare card charges →
            </Link>
          )}
          {datesOver > 0 && (
            <Link className={option} to="/joy/kept">
              Check shared spending →
            </Link>
          )}
          <Link className={option} to="/money/budget">
            Review this month’s budget →
          </Link>
        </div>
      </details>
      {review && <CoverSheet offer={review} close={() => setReview(null)} />}
      {envelope && <TakeBackSheet envelope={envelope} suggested={need} onClose={() => select(null)} />}
    </section>
  );
}
