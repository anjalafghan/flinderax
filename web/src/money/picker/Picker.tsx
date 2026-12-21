import { useRef, useState } from "react";

import { pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { PickWrite, PickerPot, PotChoice } from "@/services/generated";
import { cn } from "@/utils/cn";
import { inr, shortDate } from "../format";
import { CategoryChips } from "./CategoryChips";

/** A tap target of at least 44 px; the pot the money is taken to be stands out (inverted). */
const chipClass = cn(pillClass, "min-h-11 px-4");
const inverted = "bg-foreground text-background hover:bg-foreground";

export interface PickerProps {
  payee: string;
  amount: number;
  /** "2026-12-08": the day it left. */
  on: string;
  /** The pot to start on (the server's guess, S5-R9); the first one offered when it isn't offered. */
  guess: PickerPot;
  /** The pots, ready from the server (`rules::money::picker`): words, how each is finished, what each names and writes. */
  pots: PotChoice[];
  /** Pots this view can't finish (the split, on a transaction row). */
  without?: PickerPot[];
  /** A bank row's category now and the one the server suggests, for the chips under Just spending. */
  category?: { current: string; suggested: string | null };
  pending: boolean;
  /** `heading` replaces the sentence ("₹2,450 to <payee> on 8 Dec. What was it?"); null leaves it out. */
  heading?: string | null;
  /** What to write, as the server said (a chip's category put in); null for Split, which opens the split. */
  onPick: (pot: PotChoice, write: PickWrite | null) => void;
}

/**
 * "What was it?": the same pots for money that left Kotak, HDFC or a card (S5-R7), as the server
 * sends them. One tap on a pot that names nothing writes what it says; a pot that names something
 * (a goal, a bill, how it was saved) shows its list first. Just spending on a bank row shows the
 * category chips. A tap while the write is running sends nothing.
 */
export function Picker({ payee, amount, on: day, guess, pots: all, without = [], category, pending, heading, onPick }: PickerProps) {
  const pots = all.filter((p) => !without.includes(p.pot));
  const [chosen, setChosen] = useState<PickerPot>(pots.some((p) => p.pot === guess) ? guess : (pots[0]?.pot ?? guess));
  const [pick, setPick] = useState("");
  // A double tap lands before the parent has re-rendered as pending: the first one holds the rest off
  // for a moment, and `pending` does after that.
  const busy = useRef(false);
  const send = (pot: PotChoice, write: PickWrite | null) => {
    if (busy.current || pending) return;
    if (pot.finish !== "split") {
      busy.current = true;
      setTimeout(() => (busy.current = false), 250);
    }
    onPick(pot, write);
  };
  const current = pots.find((p) => p.pot === chosen);
  const tap = (pot: PotChoice) => {
    if (pending) return;
    setChosen(pot.pot);
    if (pot.pot !== chosen) setPick("");
    if (pot.finish === "split") send(pot, null);
    else if (pot.finish === "none" && pot.write) send(pot, pot.write);
  };
  const chip = (pot: PotChoice, c: string) => {
    const w = pot.write;
    if (w?.route === "update") send(pot, { route: "update", body: { ...w.body, category: c } });
  };
  const line = heading === undefined ? `${inr(amount)} to ${payee} on ${shortDate(day)}. What was it?` : heading;
  return (
    <div className="flex flex-col gap-3">
      {line && <p className="m-0 text-body-md font-semibold text-foreground">{line}</p>}
      <div role="group" aria-label={`What was it? ${payee}`} className="flex flex-wrap gap-2">
        {pots.map((p) => (
          <button key={p.pot} type="button" className={cn(chipClass, chosen === p.pot && inverted)} aria-pressed={chosen === p.pot} disabled={pending} onClick={() => tap(p)}>
            {p.label}
          </button>
        ))}
      </div>
      {current?.finish === "list" && (
        <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
          <Select
            aria-label={chosen === "bill" ? "Which fixed payment" : chosen === "goal" ? "What you saved for" : "How it was saved"}
            value={pick}
            onChange={(e) => setPick(e.target.value)}
            className="w-full sm:max-w-xs"
          >
            <option value="">{chosen === "bill" ? "Pick the payment" : chosen === "goal" ? "Pick what you bought" : "Pick one"}</option>
            {current.options.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </Select>
          <button
            type="button"
            className={chipClass}
            disabled={pending || pick === ""}
            onClick={() => {
              const o = current.options.find((x) => x.value === pick);
              if (o) send(current, o.write);
            }}
          >
            Save
          </button>
        </div>
      )}
      {current?.finish === "chips" && category && (
        <CategoryChips name={payee} current={category.current} suggested={category.suggested} pending={pending} onPick={(c) => chip(current, c)} />
      )}
    </div>
  );
}
