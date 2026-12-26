import { lazy, useEffect, Suspense, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Navigate } from "react-router-dom";
import { Sheet } from "@/components/ui/sheet";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { toast } from "@/components/ui/toast";
import { getCouple, keys } from "@/joy/api";
import { payeeOf } from "@/money/transactions/api";
import type { CommitmentOut, TxnRow } from "@/services/generated";
import { Payments } from "./Payments";

const SlipQuick = lazy(() => import("./SlipQuick"));
const Payment = lazy(() => import("@/money/transactions/AddTxn").then(m => ({ default: m.AddTxn })));
const Fixed = lazy(() => import("@/money/fixed/PaymentForm").then(m => ({ default: m.PaymentForm })));
const Goal = lazy(() => import("@/money/goals/GoalForm").then(m => ({ default: m.GoalForm })));
const Person = lazy(() => import("@/people/People").then(m => ({ default: m.AddPerson })));
const EditPayment = lazy(() => import("@/money/transactions/TxnForm").then(m => ({ default: m.TxnForm })));
const EditFixed = lazy(() => import("@/money/fixed/PaymentSheet").then(m => ({ default: m.PaymentSheet })));

const choices = ["Slip", "Payment", "Kept date", "Fixed payment", "Goal", "Person"] as const;
type Choice = typeof choices[number] | TxnRow | CommitmentOut;

export default function AddSheet({ onClose }: { onClose: () => void }) {
  const [choice, choose] = useState<Choice | null>(null);
  const title = !choice ? "Add" : typeof choice === "string" ? choice : "txn_id" in choice ? payeeOf(choice) : choice.label;
  return (
    <Sheet title={title} onClose={onClose} onBack={choice ? () => choose(null) : undefined}>
      {choice ? <Suspense fallback={<CardsSkeleton label="Opening the form" rows={[4]} />}>
        <Editor choice={choice} onDone={onClose} />
      </Suspense> : <>
        <div className="grid grid-cols-3 gap-2">
          {choices.map(name => <button type="button" key={name} onClick={() => choose(name)}
            className="min-h-14 rounded-input border border-separator px-1 py-2 text-label-md hover:bg-raised">{name}</button>)}
        </div>
        <h3 className="text-card-title">Update a payment</h3>
        <Payments onEdit={choose} />
      </>}
    </Sheet>
  );
}

function Editor({ choice, onDone }: { choice: Choice; onDone: () => void }) {
  const couple = useQuery({ queryKey: keys.couple, queryFn: getCouple, enabled: choice === "Slip" || choice === "Kept date" });
  if (typeof choice !== "string") return "txn_id" in choice
    ? <EditPayment t={choice} onDone={onDone} />
    : <EditFixed payment={choice} onDone={onDone} />;
  switch (choice) {
    case "Payment": return <Payment onClose={added => { if (added) toast.success("Saved"); onDone(); }} />;
    case "Fixed payment": return <Fixed onDone={onDone} />;
    case "Goal": return <Goal onDone={onDone} />;
    case "Person": return <Person onDone={onDone} />;
    default:
      if (!couple.data) return couple.error ? <p role="alert">{couple.error.message}</p> : <CardsSkeleton label="Opening Us" rows={[2]} />;
      if (couple.data.in_couple && choice === "Slip") return <SlipQuick onDone={onDone} />;
      return <LeaveSheet to={couple.data.in_couple ? "/joy/kept#add" : "/joy"} onDone={onDone} />;
  }
}

function LeaveSheet({ to, onDone }: { to: string; onDone: () => void }) {
  useEffect(onDone, [onDone]);
  return <Navigate to={to} replace />;
}
