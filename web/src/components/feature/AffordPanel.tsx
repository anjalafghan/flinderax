import { useState } from "react";

import type { AffordAnswer, AffordResult } from "@/services/types";
import { useAfford, useSaveForWant } from "@/hooks/usePlanner";
import { Button } from "@/components/ui/button";
import { ResetButton } from "@/components/ui/reset-button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { MoneyInput } from "@/components/ui/money-input";
import { formatDay } from "@/utils/dates";
import { formatINR, toPaise } from "@/utils/money";
import { cn } from "@/utils/cn";
import { buildAffordPay } from "@/utils/planner";
import { Check, Clock, PiggyBank, X } from "lucide-react";

const ANSWER: Record<
  AffordAnswer,
  { label: string; box: string; badge: string; Icon: typeof Check }
> = {
  yes: {
    label: "Yes",
    box: "border-good/40 bg-good-tint text-good",
    badge: "bg-mint",
    Icon: Check,
  },
  yes_from_savings: {
    label: "Yes, from savings",
    box: "border-warn/40 bg-warn-tint text-warn",
    badge: "bg-sky",
    Icon: PiggyBank,
  },
  wait: {
    label: "Wait",
    box: "border-warn/40 bg-warn-tint text-warn",
    badge: "bg-sun",
    Icon: Clock,
  },
  no: {
    label: "Not now",
    box: "border-over/40 bg-over-tint text-over",
    badge: "bg-coral",
    Icon: X,
  },
};

function Result({ r }: { r: AffordResult }) {
  const tone = ANSWER[r.answer];
  const body = (
    <section
      aria-label="Answer"
      data-answer={r.answer}
      className={cn(
        "space-y-3 glass rounded-2xl p-5 md:p-6 starting:scale-95 starting:opacity-0 transition-[opacity,transform] duration-500",
        tone.box,
      )}
    >
      <div className="flex items-center gap-3">
        <span
          aria-hidden
          className={cn(
            "grid h-12 w-12 shrink-0 place-items-center rounded-2xl text-background shadow-lg",
            tone.badge,
          )}
        >
          <tone.Icon className="h-6 w-6" strokeWidth={2.5} />
        </span>
        <p className="font-display text-3xl leading-none tracking-tight md:text-4xl">
          {tone.label}
        </p>
      </div>
      <p className="text-xl font-bold leading-snug">{r.headline}</p>
      {r.reasons.length > 0 && (
        <ul className="list-disc space-y-1 pl-5 text-sm">
          {r.reasons.map((reason) => (
            <li key={reason}>{reason}</li>
          ))}
        </ul>
      )}
      {r.wait_until && (
        <p className="text-sm font-medium">
          Wait until {formatDay(r.wait_until)}.
        </p>
      )}
      <p className="text-sm tabular-nums">
        Safe to spend after this:{" "}
        <span className="font-semibold">
          {formatINR(r.safe_to_spend_after_paise)}
        </span>
      </p>
      {r.monthly_paise > 0 && (
        <p className="text-sm tabular-nums">
          {formatINR(r.monthly_paise)}/month
          {r.extra_cost_paise > 0 && (
            <> · costs {formatINR(r.extra_cost_paise)} extra</>
          )}
        </p>
      )}
      <p className="rounded-md bg-background/60 p-3 text-sm text-foreground">
        Sleep on it — come back in 48 hours.
      </p>
    </section>
  );
  return body;
}

/** After a yes (or a wait): save for it as a want, a little each month moved to the reserve until its date. */
function SaveForWant({ amountPaise }: { amountPaise: number }) {
  const [name, setName] = useState("");
  const [by, setBy] = useState("");
  const save = useSaveForWant();
  if (save.isSuccess) {
    return (
      <p role="status" className="text-sm text-muted-foreground">
        Saving for {save.variables?.name}: a little goes to your reserve each month. Goals shows when it’s ready to buy.
      </p>
    );
  }
  return (
    <form
      className="form-grid"
      onSubmit={(e) => {
        e.preventDefault();
        if (!name.trim() || !by) return;
        save.mutate({ name: name.trim(), target_paise: amountPaise, target_date: by });
      }}
    >
      <div className="field">
        <Label htmlFor="want-name">What is it?</Label>
        <Input id="want-name" value={name} onChange={(e) => setName(e.target.value)} placeholder="Shoes" />
      </div>
      <div className="field">
        <Label htmlFor="want-by">When do you want it?</Label>
        <Input id="want-by" type="date" value={by} onChange={(e) => setBy(e.target.value)} />
      </div>
      <p className="col-span-full m-0 text-[13px] text-muted-foreground">
        Saved month by month out of your spending money, in the same move as your savings.
      </p>
      <div className="form-actions">
        <Button type="submit" variant="outline" disabled={!name.trim() || !by || save.isPending}>
          Save for it as a want
        </Button>
      </div>
    </form>
  );
}

export function AffordPanel() {
  const [amount, setAmount] = useState("");
  const [mode, setMode] = useState<"now" | "emi">("now");
  const [emi, setEmi] = useState({ months: "12", rate: "", fee: "" });
  const [error, setError] = useState<string | null>(null);
  const check = useAfford();

  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const amountPaise = toPaise(amount);
    if (amountPaise === null || amountPaise <= 0)
      return setError("Type what it costs, for example 45000.");
    const built = buildAffordPay(mode, emi);
    if ("error" in built) return setError(built.error);
    setError(null);
    check.mutate({ amount_paise: amountPaise, pay: built.pay });
  };

  const seg = (active: boolean) =>
    cn(
      "h-11 rounded-md border text-sm font-medium transition-colors",
      active
        ? "border-transparent bg-brand-gradient"
        : "bg-background hover:bg-accent",
    );

  return (
    <Card id="afford" className="scroll-mt-24">
      <CardHeader className="pb-4">
        <CardTitle className="text-[32px]">
          <span className="brand-text">Can I afford it?</span>
        </CardTitle>
        <p className="text-sm text-muted-foreground max-w-prose">
          Check a purchase against your budget before you buy.
        </p>
      </CardHeader>
      <CardContent className="space-y-6">
        <form onSubmit={submit} className="form-grid" noValidate>
          <div className="field col-span-full">
            <Label htmlFor="afford-amount">What does it cost?</Label>
            <MoneyInput
              id="afford-amount"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
              placeholder="45000"
            />
          </div>

          <fieldset className="field col-span-full">
            <legend className="text-sm font-medium">How will you pay?</legend>
            <div className="grid grid-cols-2 gap-2">
              <button
                type="button"
                aria-pressed={mode === "now"}
                className={seg(mode === "now")}
                onClick={() => setMode("now")}
              >
                Pay now
              </button>
              <button
                type="button"
                aria-pressed={mode === "emi"}
                className={seg(mode === "emi")}
                onClick={() => setMode("emi")}
              >
                EMI
              </button>
            </div>
          </fieldset>

          {mode === "emi" && (
            <>
              <div className="field">
                <Label htmlFor="afford-months">Months</Label>
                <Input
                  id="afford-months"
                  inputMode="numeric"
                  maxLength={3}
                  value={emi.months}
                  onChange={(e) => setEmi({ ...emi, months: e.target.value })}
                />
              </div>
              <div className="field">
                <Label htmlFor="afford-rate">Interest % a year</Label>
                <Input
                  id="afford-rate"
                  inputMode="decimal"
                  value={emi.rate}
                  onChange={(e) => setEmi({ ...emi, rate: e.target.value })}
                  placeholder="0"
                />
              </div>
              <div className="field col-span-full">
                <Label htmlFor="afford-fee">Processing fee (optional)</Label>
                <MoneyInput
                  id="afford-fee"
                  value={emi.fee}
                  onChange={(e) => setEmi({ ...emi, fee: e.target.value })}
                />
              </div>
            </>
          )}

          {error && (
            <p role="alert" className="col-span-full text-sm text-destructive">
              {error}
            </p>
          )}
          <div className="form-actions">
            <ResetButton
              label="Clear"
              onReset={() => {
                setAmount("");
                setMode("now");
                setEmi({ months: "12", rate: "", fee: "" });
                setError(null);
                check.reset();
              }}
            />
            <Button type="submit" disabled={check.isPending}>
              {check.isPending ? "Checking..." : "Check"}
            </Button>
          </div>
        </form>

        {check.data && <Result r={check.data} />}
        {check.data && check.data.answer !== "no" && check.variables && (
          <SaveForWant key={check.variables.amount_paise} amountPaise={check.variables.amount_paise} />
        )}
      </CardContent>
    </Card>
  );
}
