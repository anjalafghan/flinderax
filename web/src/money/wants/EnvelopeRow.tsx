import { ArrowDown, ArrowUp, GripVertical, MoreHorizontal } from "lucide-react";
import { useState, type DragEvent } from "react";

import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Bar, Chip, Panel, pillClass } from "@/components/ui/panel";
import { toast } from "@/components/ui/toast";
import { Select } from "@/components/ui/select";
import type { EnvelopeOut, EnvelopeStatus, QuestionView } from "@/services/generated";
import { useCards, usePlan, useQuestions } from "../api";
import { inr } from "../format";
import { useBought, useMonthly, usePause, useResume } from "./api";

const STATUS: Record<EnvelopeStatus, string> = {
  filling: "Filling",
  paused: "Paused",
  ready: "Ready",
  waiting: "Waiting",
};

type Props = {
  envelope: EnvelopeOut;
  first: boolean;
  last: boolean;
  onMove: (by: -1 | 1) => void;
  onDropOn: (draggedId: string) => void;
  onTakeBack: () => void;
  pending: boolean;
};

/** One envelope: what it holds, its line (the server's), its place in the list and what can be done with it. Only the grip drags it. */
export function EnvelopeRow({ envelope: e, first, last, onMove, onDropOn, onTakeBack, pending }: Props) {
  const [open, setOpen] = useState(false);
  const [over, setOver] = useState(false);
  const pause = usePause();
  const resume = useResume();
  const drop = (ev: DragEvent) => {
    ev.preventDefault();
    setOver(false);
    const id = ev.dataTransfer.getData("text/plain");
    if (id && id !== e.id) onDropOn(id);
  };
  // Older offline copies have no funding evidence. Never treat the allocation as cash.
  if (e.funded_paise == null) return <Panel as="li">{e.name} · Refresh to see funding</Panel>;
  const paused = e.status === "paused";
  return (
    <Panel
      as="li"
      aria-label={e.name}
      onDragOver={(ev) => {
        ev.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={drop}
      className={over ? "flex flex-col gap-2 border-foreground" : "flex flex-col gap-2"}
    >
      <div className="flex items-start gap-2">
        <span
          role="img"
          aria-label={`Drag ${e.name}`}
          draggable
          onDragStart={(ev) => {
            ev.dataTransfer.setData("text/plain", e.id);
            ev.dataTransfer.effectAllowed = "move";
          }}
          className="mt-0.5 shrink-0 cursor-grab text-muted-foreground active:cursor-grabbing"
        >
          <GripVertical aria-hidden className="h-4 w-4" />
        </span>
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <div className="flex items-baseline justify-between gap-3">
            <h3 className="m-0 truncate text-card-title text-foreground">{e.name}</h3>
            <Chip shade={paused ? "raised" : e.status === "ready" ? 1 : "raised"}>{STATUS[e.status]}</Chip>
          </div>
          <p className="m-0 font-mono text-body-sm tabular-nums text-foreground">
            {inr(e.funded_paise)} of {inr(e.target_paise)}
          </p>
        </div>
      </div>
      <Bar pct={e.target_paise > 0 ? (e.funded_paise / e.target_paise) * 100 : 0} accent={e.status === "ready" ? "emerald" : "ink"} />
      <div className="flex flex-wrap items-center justify-between gap-2">
        <p className="m-0 text-body-sm text-muted-foreground">{e.line}</p>
        <div className="flex gap-1.5">
          <button type="button" aria-label={`Move ${e.name} up`} className={pillClass} disabled={first || pending} onClick={() => onMove(-1)}>
            <ArrowUp aria-hidden className="h-3.5 w-3.5" />
          </button>
          <button type="button" aria-label={`Move ${e.name} down`} className={pillClass} disabled={last || pending} onClick={() => onMove(1)}>
            <ArrowDown aria-hidden className="h-3.5 w-3.5" />
          </button>
          <button type="button" aria-label={`More for ${e.name}`} aria-expanded={open} className={pillClass} onClick={() => setOpen(!open)}>
            <MoreHorizontal aria-hidden className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
      {open && (
        <div className="surface-enter flex flex-col gap-3 border-t border-separator pt-3">
          <Monthly envelope={e} />
          <div className="flex flex-wrap gap-2">
            {paused ? (
              <button type="button" aria-label={`Resume ${e.name}`} className={pillClass} disabled={resume.isPending} onClick={() => resume.submit({ goal_id: e.id })}>
                Resume
              </button>
            ) : (
              <button type="button" aria-label={`Pause ${e.name}`} className={pillClass} disabled={pause.isPending || e.status === "ready"} onClick={() => pause.submit({ goal_id: e.id })}>
                Pause this month
              </button>
            )}
            <button type="button" aria-label={`Take back from ${e.name}`} className={pillClass} disabled={e.saved_paise <= 0} onClick={onTakeBack}>
              Take back
            </button>
          </div>
          <Bought envelope={e} />
          {[pause, resume].map((w, i) => w.error && <p key={i} className="m-0 text-body-sm text-accent-red">{w.error.message}</p>)}
          {[pause, resume].map((w, i) => w.said && !w.error && <p key={`s${i}`} className="m-0 text-body-sm text-foreground">{w.said}</p>)}
        </div>
      )}
    </Panel>
  );
}

/** Its monthly amount as typed (the server reads the rupees), or back to following its date. */
function Monthly({ envelope: e }: { envelope: EnvelopeOut }) {
  const [text, setText] = useState("");
  const write = useMonthly();
  const id = `monthly-${e.id}`;
  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>{e.name} a month</Label>
      <div className="flex flex-wrap items-center gap-2">
        <MoneyInput id={id} value={text} placeholder={inr(e.monthly_paise)} onChange={(ev) => setText(ev.target.value)} className="w-32" />
        <button type="button" aria-label={`Save ${e.name} a month`} className={pillClass} disabled={write.isPending || text.trim() === ""} onClick={() => write.submit({ goal_id: e.id, monthly: text }, () => setText(""))}>
          Save
        </button>
        {e.monthly_set && e.wish_by && (
          <button type="button" className={pillClass} disabled={write.isPending} onClick={() => write.submit({ goal_id: e.id, monthly_paise: null })}>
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
function Bought({ envelope: e }: { envelope: EnvelopeOut }) {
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
    setAsking(false);
    toast(say);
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
    <fieldset className="m-0 flex flex-col gap-2 rounded-card border border-separator p-3">
      <legend className="px-1 text-label-sm text-foreground">Bought {e.name}: paid from</legend>
      <div role="radiogroup" aria-label="Paid from" className="flex flex-wrap gap-2">
        {(["spending", "reserve", "card"] as const).map((r) => (
          <button key={r} type="button" role="radio" aria-checked={from === r} className={from === r ? `${pillClass} bg-foreground text-background hover:bg-foreground` : pillClass} onClick={() => setFrom(r)}>
            {label(r)}
          </button>
        ))}
      </div>
      {from === "spending" ? (
        <div className="flex flex-col gap-1.5">
          {priceField}
          <p className="m-0 text-body-sm text-muted-foreground">
            Only the funded portion, up to {inr(e.funded_paise)}, can move from {name("reserve")} to {name("spending")}.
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
