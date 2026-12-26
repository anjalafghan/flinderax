import { useState } from "react";

import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { Chip, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { AffordAnswer, AffordBody, WantsOut } from "@/services/generated";
import { cn } from "@/utils/cn";
import { HowLine } from "../HowLine";
import { inr } from "../format";
import { SaveAnyway } from "../SaveAnyway";
import { useAfford, useAffordApply, useBought } from "./api";
import { Sheet } from "@/components/ui/sheet";

/** "14.5" (% a year) -> 1450 basis points; a rate, not money. Blank is a no-cost EMI. */
function bps(text: string): number {
  const n = Number(text.trim().replace(/%$/, ""));
  return Number.isFinite(n) ? Math.round(n * 100) : -1;
}

/**
 * "Can I afford…?": the price, when, an envelope to pay from, and now or on EMI. The answer is the
 * server's: its headline, its sum, its steps; "Do this" carries out exactly what was shown.
 */
export function AffordSheet({ wants, onClose }: { wants: WantsOut; onClose: () => void }) {
  const [price, setPrice] = useState("");
  const [when, setWhen] = useState("now");
  const [envelope, setEnvelope] = useState("");
  const [emi, setEmi] = useState(false);
  const [months, setMonths] = useState("6");
  const [rate, setRate] = useState("");
  const [fee, setFee] = useState("");
  const afford = useAfford();
  const [asked, setAsked] = useState<AffordBody | null>(null);
  const ask = () => {
    const body: AffordBody = {
      amount_paise: null,
      amount: price,
      when: emi ? "now" : when,
      envelope_id: emi ? null : envelope || null,
      fee: emi && fee.trim() ? fee : null,
      pay: emi ? { mode: "emi", months: Number(months), rate_bps: rate.trim() ? bps(rate) : 0, fee_paise: 0 } : { mode: "now" },
    };
    setAsked(body);
    afford.mutate(body);
  };
  // A changed question needs asking again before anything is done about the old answer.
  const answer = asked && afford.data && !afford.isPending ? afford.data : null;
  const touched = () => afford.reset();
  return (
    <Sheet title="Can I afford…?" onClose={onClose}>
      <div className="grid grid-cols-2 gap-3">
        <div className="col-span-2 flex flex-col gap-1.5 md:col-span-1">
          <Label htmlFor="afford-price">Price</Label>
          <MoneyInput id="afford-price" value={price} onChange={(e) => (setPrice(e.target.value), touched())} />
        </div>
        <div className="col-span-2 flex flex-col gap-1.5 md:col-span-1">
          <Label htmlFor="afford-when">When</Label>
          <Select id="afford-when" disabled={emi} value={emi ? "now" : when} onChange={(e) => (setWhen(e.target.value), touched())}>
            <option value="now">Now</option>
            {wants.months.map((m) => (
              <option key={m.value} value={m.value}>
                {m.word}
              </option>
            ))}
          </Select>
        </div>
        {!emi && wants.envelopes.length > 0 && (
          <div className="col-span-2 flex flex-col gap-1.5">
            <Label htmlFor="afford-envelope">From an envelope</Label>
            <Select id="afford-envelope" value={envelope} onChange={(e) => (setEnvelope(e.target.value), touched())}>
              <option value="">None</option>
              {wants.envelopes.map((e) => (
                <option key={e.id} value={e.id}>
                  {e.name}
                </option>
              ))}
            </Select>
          </div>
        )}
      </div>
      <div role="radiogroup" aria-label="How to pay" className="flex gap-2">
        {[
          ["Pay now", false],
          ["EMI", true],
        ].map(([label, on]) => (
          <button
            key={String(label)}
            type="button"
            role="radio"
            aria-checked={emi === on}
            className={cn(pillClass, emi === on && "bg-foreground text-background hover:bg-foreground")}
            onClick={() => (setEmi(on as boolean), touched())}
          >
            {label}
          </button>
        ))}
      </div>
      {emi && (
        <div className="grid grid-cols-3 gap-3">
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="afford-months">Months</Label>
            <Input id="afford-months" type="number" min={1} max={24} value={months} onChange={(e) => (setMonths(e.target.value), touched())} />
          </div>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="afford-rate">Interest % a year</Label>
            <Input id="afford-rate" inputMode="decimal" placeholder="0" value={rate} onChange={(e) => (setRate(e.target.value), touched())} />
          </div>
          <div className="flex flex-col gap-1.5">
            <Label htmlFor="afford-fee">Fee</Label>
            <MoneyInput id="afford-fee" value={fee} onChange={(e) => (setFee(e.target.value), touched())} />
          </div>
        </div>
      )}
      <button type="button" className={pillClass} disabled={price.trim() === "" || afford.isPending} onClick={ask}>
        Ask
      </button>
      {afford.error && <p className="m-0 text-body-sm text-accent-red">{afford.error.message}</p>}
      {answer && asked && <Answer answer={answer} asked={asked} onDone={onClose} />}
    </Sheet>
  );
}

/** The server's answer and the one thing to do about it, if there is one. */
function Answer({ answer, asked, onDone }: { answer: AffordAnswer; asked: AffordBody; onDone: () => void }) {
  const apply = useAffordApply();
  const bought = useBought();
  const [name, setName] = useState("");
  const later = answer.verdict === "fits_later";
  const needsName = later && answer.new_envelope !== null && answer.new_envelope.goal_id === null;
  // What "Do this" does: the steps for FitsIf / FitsLater; "Bought" when a named envelope covers it.
  const doThis =
    answer.verdict === "fits_if" || later
      ? () => apply.submit({ ask: asked, steps: answer.steps, name: needsName ? name.trim() : null }, onDone)
      : answer.verdict === "fits_now" && asked.envelope_id
        ? () => bought.submit({ goal_id: asked.envelope_id!, price: asked.amount ?? "", paid_from: { from: "spending" } }, onDone)
        : null;
  const pending = apply.isPending || bought.isPending;
  const error = apply.error ?? bought.error;
  return (
    <div aria-live="polite" className="surface-enter flex flex-col gap-3 border-t border-separator pt-4">
      <p className="m-0 text-card-title text-foreground">{answer.headline}</p>
      {answer.say && <p className="m-0 text-body-md text-foreground">{answer.say}</p>}
      <HowLine how={answer.how} />
      {answer.emi && (
        <div className="flex flex-wrap gap-2">
          {answer.verdict !== "emi_risky" && <strong className="w-full">{answer.emi.assessment}</strong>}
          {answer.emi.warnings?.map((w) => <p key={w} className="w-full text-body-sm text-accent-red">{w}</p>)}
          <Chip>{inr(answer.emi.monthly_paise)} a month</Chip>
          <Chip>{inr(answer.emi.total_paise)} total</Chip>
          {answer.emi.fees_paise > 0 && <Chip>{inr(answer.emi.fees_paise)} fee including GST</Chip>}
          <Chip>{inr(answer.emi.extra_paise)} extra</Chip>
          <p className="m-0 w-full text-body-sm text-muted-foreground">{answer.emi.kept_text}</p>
          <p className="m-0 w-full text-body-sm text-muted-foreground">
            Assumes the first instalment next month and 18% GST on the processing fee. Check the lender’s schedule for taxes on interest and other charges.
          </p>
        </div>
      )}
      {answer.steps.length > 0 && (
        <ul aria-label="Steps" className="m-0 flex list-none flex-col gap-1.5 p-0">
          {answer.steps.map((s) => (
            <li key={`${s.kind}-${s.goal_id}`} className="flex items-baseline justify-between gap-3 text-body-sm">
              <span className="text-foreground">{s.effect}</span>
              <span className="shrink-0 font-mono tabular-nums text-muted-foreground">{inr(s.paise)}</span>
            </li>
          ))}
        </ul>
      )}
      {later && answer.steps.length > 0 && (
        <p className="m-0 text-body-sm text-muted-foreground">
          These pauses are done when the month comes: pause each one then. "Do this" sets up the envelope now.
        </p>
      )}
      {needsName && (
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="afford-name">Name the new envelope</Label>
          <Input id="afford-name" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
      )}
      {doThis && (
        <button type="button" className={pillClass} disabled={pending || (needsName && name.trim() === "")} onClick={doThis}>
          Do this
        </button>
      )}
      {error && <p className="m-0 text-body-sm text-accent-red">{error.message}</p>}
      <SaveAnyway write={apply} />
    </div>
  );
}
