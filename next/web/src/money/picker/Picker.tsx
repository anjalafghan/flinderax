import { useRef, useState } from "react";

import { pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import type { Choice, Choices } from "@/services/generated";
import { cn } from "@/utils/cn";
import { inr, shortDate } from "../format";
import { CategoryChips } from "./CategoryChips";
import { type Pot, type Source, pickKind, potWords, step1, step2 } from "./choices";

/** A tap target of at least 44 px; the pot the money is taken to be stands out (inverted). */
const chip = cn(pillClass, "min-h-11 px-4");
const inverted = "bg-foreground text-background hover:bg-foreground";

export interface PickerProps {
  source: Source;
  payee: string;
  amount: number;
  /** "2026-12-08": the day it left. */
  on: string;
  /** The pot to start on (S5-R9); the first one offered when it isn't offered. */
  guess: Pot;
  /** What a Kotak question offers; for a bank row, the lists the pots are built from. */
  choices: Choices | null;
  /** Goals to name when there are no `choices`. */
  goals?: Choice[];
  /** Pots to leave out (a date, for money from before). */
  without?: Pot[];
  /** A bank row's category now and the one the server suggests, for the chips under Just spending. */
  category?: { current: string; suggested: string | null };
  pending: boolean;
  /** `heading` replaces the sentence ("₹2,450 to <payee> on 8 Dec. What was it?"); null leaves it out. */
  heading?: string | null;
  onPick: (pot: Pot, pick: string) => void;
}

/**
 * "What was it?": the same pots for money that left Kotak, HDFC or a card (S5-R7). One tap on a pot
 * that names nothing answers; a pot that names something (a goal, a bill, how it was saved) shows its
 * list first. Just spending on a bank row shows the category chips. A tap while the write is
 * running sends nothing.
 */
export function Picker({ source, payee, amount, on: day, guess, choices, goals, without = [], category, pending, heading, onPick }: PickerProps) {
  const pots = step1(source, choices).filter((p) => !without.includes(p));
  const [chosen, setChosen] = useState<Pot>(pots.includes(guess) ? guess : (pots[0] ?? guess));
  const [pick, setPick] = useState("");
  // A double tap lands before the parent has re-rendered as pending: the first one holds the rest off
  // for a moment, and `pending` does after that.
  const busy = useRef(false);
  const send = (pot: Pot, value: string) => {
    if (busy.current || pending) return;
    if (pot !== "split") {
      busy.current = true;
      setTimeout(() => (busy.current = false), 250);
    }
    onPick(pot, value);
  };
  const options = step2(chosen, choices, goals, source);
  const kind = pickKind(chosen, source, options);
  const tap = (pot: Pot) => {
    if (pending) return;
    const o = step2(pot, choices, goals, source);
    const k = pickKind(pot, source, o);
    setChosen(pot);
    if (pot !== chosen) setPick("");
    if (k === "none") send(pot, o.length === 1 ? o[0]!.value : "");
  };
  const line = heading === undefined ? `${inr(amount)} to ${payee} on ${shortDate(day)}. What was it?` : heading;
  return (
    <div className="flex flex-col gap-3">
      {line && <p className="m-0 text-body-md font-semibold text-foreground">{line}</p>}
      <div role="group" aria-label={`What was it? ${payee}`} className="flex flex-wrap gap-2">
        {pots.map((p) => (
          <button key={p} type="button" className={cn(chip, chosen === p && inverted)} aria-pressed={chosen === p} disabled={pending} onClick={() => tap(p)}>
            {potWords(p)}
          </button>
        ))}
      </div>
      {kind === "list" && (
        <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
          <Select
            aria-label={chosen === "bill" ? "Which fixed payment" : chosen === "goal" ? "What you saved for" : "How it was saved"}
            value={pick}
            onChange={(e) => setPick(e.target.value)}
            className="w-full sm:max-w-xs"
          >
            <option value="">{chosen === "bill" ? "Pick the payment" : chosen === "goal" ? "Pick what you bought" : "Pick one"}</option>
            {options.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </Select>
          <button type="button" className={chip} disabled={pending || pick === ""} onClick={() => send(chosen, pick)}>
            Save
          </button>
        </div>
      )}
      {kind === "chips" && category && (
        <CategoryChips name={payee} current={category.current} suggested={category.suggested} pending={pending} onPick={(c) => send("myself", c)} />
      )}
    </div>
  );
}
