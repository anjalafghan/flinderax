import { CardsSkeleton } from "@/components/ui/skeleton";
import { useState } from "react";

import { Sheet } from "@/components/ui/sheet";
import { BudgetList } from "../BudgetList";
import { Chip, Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Retry } from "@/components/ui/retry";
import { PaymentSheet } from "./PaymentSheet";
import type { CommitmentOut } from "@/services/generated";
import { cn } from "@/utils/cn";
import { inr } from "../format";
import { categoryLabel } from "../transactions/categories";
import { useAccounts, useCards } from "../api";
import { todayIst } from "@/utils/day";
import { useCommitments } from "./api";
import { PaymentForm } from "./PaymentForm";
import { byDay, paidByLine, scheduleLine, tagsOf, type PayerNames } from "./words";

export function FixedPayments() {
  const list = useCommitments();
  const accounts = useAccounts();
  const cards = useCards();
  const names: PayerNames = { accounts: accounts.data ?? [], cards: cards.data?.cards ?? [] };
  const today = todayIst();
  const [editing, setEditing] = useState<CommitmentOut | "new" | null>(null);
  const done = () => setEditing(null);
  return (
    <section id="fixed" aria-labelledby="fixed-h" className="flex scroll-mt-32 flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <SectionHead id="fixed-h" title="Fixed payments" />
        <button type="button" className={pillClass} onClick={() => setEditing("new")}>Add a fixed payment</button>
      </div>
      {editing && (
        <Sheet title={editing === "new" ? "Add a fixed payment" : editing.label} onClose={done}>
          {editing === "new" ? <PaymentForm onDone={done} /> : <PaymentSheet payment={editing} onDone={done} />}
        </Sheet>
      )}
      {list.isError ? (
        <Retry message="The fixed payments didn't load." onRetry={() => void list.refetch()} />
      ) : list.data && list.data.length === 0 ? (
        <Panel as="div">
          <p className="m-0 text-body-md text-muted-foreground">No fixed payments yet. Add rent, bills and anything else paid every month.</p>
        </Panel>
      ) : !list.data ? (
        <CardsSkeleton label="Loading fixed payments" rows={[6]} />
      ) : (
        groups(byDay(list.data)).map((g) => (
          <section key={g.title} aria-label={g.title} className="flex flex-col gap-3">
            <SectionHead as="h3" title={g.title} note={g.monthly > 0 ? `${inr(g.monthly)} a month` : undefined} />
            <Panel as="div" className="p-0 md:p-0">
              <BudgetList rows={g.rows} className="m-0 list-none divide-y divide-separator p-0" label={g.title}>
                {(c) => <Row key={c.commitment_id} payment={c} paidBy={paidByLine(c, names, today)} today={today} onEdit={() => setEditing(c)} />}
              </BudgetList>
            </Panel>
          </section>
        ))
      )}
    </section>
  );
}

/** Every month (with what it comes to), then the ones that come less often, then the ones switched off. */
function groups(rows: CommitmentOut[]) {
  const every = (c: CommitmentOut) => c.frequency !== "yearly" && c.every_months <= 1;
  const on = rows.filter((c) => c.active);
  return [
    { title: "Every month", rows: on.filter(every), monthly: on.filter(every).reduce((sum, c) => sum + c.amount_paise, 0) },
    { title: "Less often", rows: on.filter((c) => !every(c)), monthly: 0 },
    { title: "Switched off", rows: rows.filter((c) => !c.active), monthly: 0 },
  ].filter((g) => g.rows.length > 0);
}

function Row({ payment: c, paidBy, today, onEdit }: {
  payment: CommitmentOut;
  paidBy: string | null;
  today: string;
  onEdit: () => void;
}) {
  const tags = tagsOf(c, today);
  return (
    <li className={cn("relative flex flex-col gap-1 px-4 py-3 md:px-6", !c.active && "text-muted-foreground")}>
      <button type="button" aria-label={`Change ${c.label}`} aria-haspopup="dialog" className="absolute inset-0 w-full hover:bg-foreground/5" onClick={onEdit} />
      <h4 className="m-0 truncate text-body-md font-semibold text-foreground">{c.label}</h4>
        <p className="m-0 font-mono text-body-sm tabular-nums">{scheduleLine(c)}</p>
        <p className="m-0 text-body-sm text-muted-foreground">{categoryLabel(c.category)}</p>
        {paidBy && <p className="m-0 text-body-sm text-muted-foreground">{paidBy}</p>}
        {c.emi && <p className="m-0 text-body-sm text-muted-foreground">The EMI on the card's page: one entry, counted once.</p>}
        {tags.length > 0 && (
          <div className="flex flex-wrap gap-1.5 pt-1">
            {tags.map((t) => (
              <Chip key={t}>{t}</Chip>
            ))}
          </div>
        )}
    </li>
  );
}
