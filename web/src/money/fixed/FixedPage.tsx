import { CardsSkeleton } from "@/components/ui/skeleton";
import { MoreHorizontal } from "lucide-react";
import { useId, useState } from "react";

import { ConfirmButton } from "@/components/ui/confirm-button";
import { PageTitle } from "@/components/ui/page-title";
import { Chip, Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Retry } from "@/components/ui/retry";
import { toast } from "@/components/ui/toast";
import type { CommitmentOut } from "@/services/generated";
import { cn } from "@/utils/cn";
import { inr, monthAndYear } from "../format";
import { categoryLabel } from "../transactions/categories";
import { useAccounts, useCards } from "../api";
import { todayIst } from "@/utils/day";
import { useCommitments, useDeleteCommitment, usePutOff, usePutOffUndo } from "./api";
import { PaymentForm } from "./PaymentForm";
import { byDay, paidByLine, scheduleLine, tagsOf, type PayerNames } from "./words";

const tall = "min-h-11 px-4";

/**
 * Fixed payments (`/money/fixed`): rent, bills, autopays, anything paid on the same day each month or
 * set aside for one that comes every few months or once a year. Add, edit, pause, put off a month and
 * delete. Every save refreshes the plan, so Needs and the money in hand follow it.
 */
export default function FixedPage() {
  const list = useCommitments();
  const accounts = useAccounts();
  const cards = useCards();
  const names: PayerNames = { accounts: accounts.data ?? [], cards: cards.data?.cards ?? [] };
  const today = todayIst();
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  const putOff = usePutOff();
  const undo = usePutOffUndo();
  const del = useDeleteCommitment();
  const failed = putOff.error ?? undo.error ?? del.error;

  // A new action starts clean: an earlier refusal is not about it.
  const fresh = () => {
    putOff.reset();
    undo.reset();
    del.reset();
  };

  const askPutOff = (c: CommitmentOut) => {
    fresh();
    putOff.submit({ id: c.commitment_id }, (out) =>
      toast(`${c.label} put off to ${monthAndYear(out.first_month)}`, {
        action: {
          label: "Undo",
          onClick: () => {
            fresh();
            undo.submit({ id: c.commitment_id });
          },
        },
      }),
    );
  };
  const remove = (c: CommitmentOut) => {
    fresh();
    del.submit({ id: c.commitment_id }, () => toast.success(`${c.label} deleted`));
  };

  return (
    <div className="flex flex-col gap-4">
      <PageTitle
        title="Fixed payments"
        sub="Paid on the same day each month, or set aside for one that comes later."
        action={
          !adding && (
            <button type="button" className={cn(pillClass, tall)} onClick={() => (setAdding(true), setEditing(null))}>
              Add a fixed payment
            </button>
          )
        }
      />
      {adding && <PaymentForm onDone={() => setAdding(false)} />}
      {failed && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {failed.message}
        </p>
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
            <SectionHead title={g.title} note={g.monthly > 0 ? `${inr(g.monthly)} a month` : undefined} />
          <Panel as="div" className="p-0 md:p-0">
            <ul className="m-0 list-none divide-y divide-separator p-0" aria-label={g.title}>
              {g.rows.map((c) =>
                editing === c.commitment_id ? (
                  <li key={c.commitment_id} className="p-2 md:p-3">
                    <PaymentForm payment={c} onDone={() => setEditing(null)} />
                  </li>
                ) : (
                  <Row
                    key={c.commitment_id}
                    payment={c}
                    paidBy={paidByLine(c, names, today)}
                    today={today}
                    onEdit={() => (setEditing(c.commitment_id), setAdding(false))}
                    onPutOff={() => askPutOff(c)}
                    onDelete={() => remove(c)}
                    busy={putOff.isPending || del.isPending}
                  />
                ),
              )}
            </ul>
          </Panel>
          </section>
        ))
      )}
    </div>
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

function Row({
  payment: c,
  paidBy,
  today,
  onEdit,
  onPutOff,
  onDelete,
  busy,
}: {
  payment: CommitmentOut;
  /** "Paid by Main Card · 1 left". */
  paidBy: string | null;
  today: string;
  onEdit: () => void;
  onPutOff: () => void;
  onDelete: () => void;
  busy: boolean;
}) {
  // Only a payment every few months, still running, can wait a month.
  const canPutOff = c.active && c.frequency !== "yearly" && c.every_months > 1;
  const tags = tagsOf(c, today);
  const [open, setOpen] = useState(false);
  const panel = useId();
  return (
    <li className={cn("flex flex-col gap-3 px-4 py-3 md:px-6", !c.active && "text-muted-foreground")}>
      <div className="flex items-center justify-between gap-3">
      <div className="flex min-w-0 flex-col gap-1">
        <h3 className="m-0 break-words text-body-md font-semibold text-foreground">{c.label}</h3>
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
      </div>
        <button type="button" className={cn(pillClass, "w-11 border-separator px-0")} aria-label={`Change ${c.label}`} aria-expanded={open} aria-controls={panel} onClick={() => setOpen(!open)}>
          <MoreHorizontal aria-hidden className="h-4 w-4" />
        </button>
      </div>
      <div id={panel} hidden={!open} className={open ? "surface-enter flex flex-wrap gap-2" : undefined}>
        <button type="button" className={cn(pillClass, tall)} onClick={onEdit}>
          Edit
        </button>
        {canPutOff && (
          <button type="button" className={cn(pillClass, tall)} disabled={busy} onClick={onPutOff}>
            Put off a month
          </button>
        )}
        <ConfirmButton confirmLabel="Tap again to delete" disabled={busy} onConfirm={onDelete}>
          Delete
        </ConfirmButton>
      </div>
    </li>
  );
}
