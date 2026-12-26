import { useState } from "react";

import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { Sheet } from "@/components/ui/sheet";
import { toast } from "@/components/ui/toast";
import type { EnvelopeOut, QuestionView } from "@/services/generated";
import { cn } from "@/utils/cn";
import { useCards, usePlan, useQuestions } from "../api";
import { inr } from "../format";
import { reordered, useBought, useMonthly, useOrder, usePause, useResume, useWants } from "./api";
import { TakeBackForm } from "./TakeBackSheet";

type Props = { envelope: EnvelopeOut; onDone: () => void };

export function WantSheet({ envelope: e, onDone }: Props) {
  const [taking, setTaking] = useState(false);
  // The monthly amount as typed. While it is unsaved, nothing beside it may close the sheet over it.
  const [monthly, setMonthly] = useState("");
  const unsaved = monthly.trim() !== "";
  const pause = usePause();
  const resume = useResume();
  const order = useOrder();
  const paused = e.status === "paused";
  const toggle = paused ? resume : pause;
  const envelopes = [...(useWants().data?.envelopes ?? [])].sort((a, b) => a.position - b.position);
  const at = envelopes.findIndex((row) => row.id === e.id);
  const move = (by: -1 | 1) => order.submit({ goal_ids: reordered(envelopes, e.id, at + by) });
  const failed = toggle.error ?? order.error;
  return (
    <Sheet title={e.name} onClose={onDone}>
      <Monthly envelope={e} text={monthly} setText={setMonthly} onDone={onDone} />
      {unsaved && <p className="m-0 text-body-sm text-muted-foreground">Save the monthly amount first.</p>}
      <fieldset disabled={unsaved} className="flex min-w-0 flex-col gap-4 border-0 p-0">
        <div className="flex flex-wrap gap-2">
          <button type="button" aria-label={`${paused ? "Resume" : "Pause"} ${e.name}`} className={pillClass} disabled={toggle.isPending || e.status === "ready"} onClick={() => toggle.submit({ goal_id: e.id }, ({ say }) => {
            toast(say);
            onDone();
          })}>
            {paused ? "Resume" : "Pause this month"}
          </button>
          <button type="button" aria-label={`Take back from ${e.name}`} aria-expanded={taking} className={pillClass} disabled={e.saved_paise <= 0} onClick={() => setTaking(!taking)}>
            Take back
          </button>
        </div>
        {taking && <TakeBackForm envelope={e} onClose={onDone} />}
        <Bought envelope={e} onDone={onDone} />
      </fieldset>
      <div className="flex flex-wrap gap-2 border-t border-separator pt-4">
        <button type="button" aria-label={`Move ${e.name} up`} className={pillClass} disabled={at <= 0 || order.isPending} onClick={() => move(-1)}>
          Move up
        </button>
        <button type="button" aria-label={`Move ${e.name} down`} className={pillClass} disabled={at < 0 || at === envelopes.length - 1 || order.isPending} onClick={() => move(1)}>
          Move down
        </button>
      </div>
      {failed && <p role="alert" className="m-0 text-body-sm text-accent-red">{failed.message}</p>}
    </Sheet>
  );
}

/** Its monthly amount as typed (the server reads the rupees), or back to following its date. */
function Monthly({ envelope: e, text, setText, onDone }: Props & { text: string; setText: (v: string) => void }) {
  const write = useMonthly();
  const saved = () => {
    toast.success("Saved");
    onDone();
  };
  const id = `monthly-${e.id}`;
  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>{e.name} a month</Label>
      <div className="flex flex-wrap items-center gap-2">
        <MoneyInput id={id} value={text} placeholder={inr(e.monthly_paise)} onChange={(ev) => setText(ev.target.value)} className="w-32" />
        <button type="button" aria-label={`Save ${e.name} a month`} className={pillClass} disabled={write.isPending || text.trim() === ""} onClick={() => write.submit({ goal_id: e.id, monthly: text }, saved)}>
          Save
        </button>
        {e.monthly_set && e.wish_by && (
          <button type="button" className={pillClass} disabled={write.isPending} onClick={() => write.submit({ goal_id: e.id, monthly_paise: null }, saved)}>
            Follow its date
          </button>
        )}
      </div>
      {write.error && <p className="m-0 text-body-sm text-accent-red">{write.error.message}</p>}
    </div>
  );
}

/** Kotak withdrawals still to answer that this envelope could have paid: its picker offers it as a want. */
function withdrawals(qs: QuestionView[] | undefined, goalId: string): QuestionView[] {
  const want = `want:${goalId}`;
  return (qs ?? []).filter((q) => !q.txn_id.startsWith("before:") && q.answered_paise === 0 && q.picker.some((p) => p.options.some((o) => o.value === want)));
}

/**
 * "Bought it": paid from the spending account (the price as typed; what the envelope holds comes
 * back as a take back to move), or from Kotak, which answers that withdrawal at its own figure.
 */
function Bought({ envelope: e, onDone }: Props) {
  const [asking, setAsking] = useState(false);
  const [from, setFrom] = useState<"spending" | "reserve" | "card">("spending");
  const [price, setPrice] = useState("");
  const [txn, setTxn] = useState("");
  const [card, setCard] = useState("");
  const plan = usePlan();
  const cards = useCards();
  const questions = useQuestions();
  const write = useBought();
  const name = (role: "spending" | "reserve") => plan.data?.accounts.find((a) => a.role === role)?.name ?? (role === "spending" ? "Spending account" : "Savings");
  const picks = withdrawals(questions.data, e.id);
  const picked = picks.find((q) => q.txn_id === txn);
  if (!asking)
    return (
      <div>
        <button type="button" aria-label={`Bought ${e.name}`} className={pillClass} onClick={() => setAsking(true)}>
          Bought it
        </button>
      </div>
    );
  // A one-off envelope disappears on refresh. Keep the result visible after unmount.
  const saved = ({ say }: { say: string }) => {
    toast(say);
    onDone();
  };
  const save = () =>
    from === "spending"
      ? write.submit({ goal_id: e.id, price, paid_from: { from: "spending" } }, saved)
      : from === "card"
        ? card && write.submit({ goal_id: e.id, price, paid_from: { from: "card", card_id: card } }, saved)
        : picked && write.submit({ goal_id: e.id, price_paise: picked.amount_paise, paid_from: { from: "reserve", txn_id: picked.txn_id } }, saved);
  const label = (r: "spending" | "reserve" | "card") => (r === "card" ? "A card" : name(r));
  const priceField = (
    <>
      <Label htmlFor={`price-${e.id}`}>Price</Label>
      <MoneyInput id={`price-${e.id}`} value={price} onChange={(ev) => setPrice(ev.target.value)} className="w-40" />
    </>
  );
  return (
    <fieldset className="surface-enter m-0 flex flex-col gap-2 rounded-card border border-separator p-3">
      <legend className="px-1 text-label-sm text-foreground">Bought {e.name}: paid from</legend>
      <div role="radiogroup" aria-label="Paid from" className="flex flex-wrap gap-2">
        {(["spending", "reserve", "card"] as const).map((r) => (
          <button key={r} type="button" role="radio" aria-checked={from === r} className={cn(pillClass, from === r && "bg-foreground text-background hover:bg-foreground")} onClick={() => setFrom(r)}>
            {label(r)}
          </button>
        ))}
      </div>
      {from === "spending" ? (
        <div className="flex flex-col gap-1.5">
          {priceField}
          <p className="m-0 text-body-sm text-muted-foreground">
            Only what is really saved, up to {inr(e.funded_paise)}, can move from {name("reserve")} to {name("spending")}.
          </p>
        </div>
      ) : from === "card" ? (
        <div className="flex flex-col gap-1.5">
          <Label htmlFor={`card-${e.id}`}>Which card</Label>
          <Select id={`card-${e.id}`} value={card} onChange={(ev) => setCard(ev.target.value)}>
            <option value="">Pick it</option>
            {(cards.data?.cards ?? []).map((c) => (
              <option key={c.card_id} value={c.card_id}>
                {c.card_name}
              </option>
            ))}
          </Select>
          {priceField}
          <p className="m-0 text-body-sm text-muted-foreground">
            Up to {inr(e.funded_paise)} stays in {name("reserve")} for the card bill.
          </p>
        </div>
      ) : picks.length === 0 ? (
        <p className="m-0 text-body-sm text-muted-foreground">No {name("reserve")} withdrawal to pick yet. It shows here once the bank's text has arrived.</p>
      ) : (
        <div className="flex flex-col gap-1.5">
          <Label htmlFor={`txn-${e.id}`}>Which withdrawal</Label>
          <Select id={`txn-${e.id}`} value={txn} onChange={(ev) => setTxn(ev.target.value)}>
            <option value="">Pick it</option>
            {picks.map((q) => (
              <option key={q.txn_id} value={q.txn_id}>
                {q.text}
              </option>
            ))}
          </Select>
        </div>
      )}
      <div className="flex flex-wrap gap-2">
        <button type="button" className={pillClass} disabled={write.isPending || (from === "reserve" ? !picked : price.trim() === "" || (from === "card" && !card))} onClick={save}>
          Save bought
        </button>
        <button type="button" className={pillClass} onClick={() => setAsking(false)}>
          Not now
        </button>
      </div>
      {write.error && <p className="m-0 text-body-sm text-accent-red">{write.error.message}</p>}
    </fieldset>
  );
}
