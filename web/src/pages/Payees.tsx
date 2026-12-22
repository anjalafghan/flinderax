import { CardsSkeleton } from "@/components/ui/skeleton";
import { useState } from "react";

import { Panel, BackLink, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { toast } from "@/components/ui/toast";
import { inr, shortDate } from "@/money/format";
import { payeeName } from "@/money/payee";
import { PAYEE_DAYS, useCategorizePayee, usePayees, useRecategorize } from "@/money/transactions/api";
import { CATEGORIES, categoryLabel } from "@/money/transactions/categories";
import { CategoryOptions } from "@/money/transactions/CategoryOptions";
import { Remembered } from "@/money/transactions/Remembered";
import type { PayeeRow } from "@/services/generated";

// Office travel and transfers are filed one row at a time (the server refuses them for a payee).
/** A payee is never filed as one of these by a rule: they are filed one row at a time. */
const NOT_FILED = ["uncategorized", "office_travel", "transfer"] as const;

function Payee({ p }: { p: PayeeRow }) {
  const file = useCategorizePayee();
  const [category, setCategory] = useState(CATEGORIES.some((c) => c.value === p.suggestion && !(NOT_FILED as readonly string[]).includes(c.value)) ? p.suggestion! : "");
  const [remember, setRemember] = useState(true);
  const submit = () =>
    file.submit({ payee: p.payee, category, remember, days: PAYEE_DAYS }, (r) => toast(`Filed ${r.updated} from ${payeeName(p.payee)} under ${categoryLabel(category)}`));
  return (
    <li aria-label={p.payee} className="flex flex-col gap-2 border-b border-separator py-3 last:border-b-0">
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-0.5">
          <p className="m-0 truncate text-label-md text-foreground" title={p.payee}>{payeeName(p.payee)}</p>
          <p className="m-0 text-body-sm text-muted-foreground">
            {p.count} {p.count === 1 ? "payment" : "payments"} · last {shortDate(p.last_on)}
          </p>
          {p.sample && p.sample !== p.payee && <p className="m-0 truncate font-mono text-body-sm text-muted-foreground">{p.sample}</p>}
        </div>
        <p className="m-0 shrink-0 font-mono text-metric-md tabular-nums text-foreground">{inr(p.paise)}</p>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <Select
          aria-label={`Category for ${p.payee}`}
          value={category}
          onChange={(e) => setCategory(e.target.value)}
          disabled={file.isPending}
          className="h-11 w-auto min-w-40 md:h-9"
        >
          {!category && <option value="">Pick a category</option>}
          <CategoryOptions exclude={NOT_FILED} />
        </Select>
        <label className="inline-flex min-h-11 items-center gap-1.5 text-body-sm text-muted-foreground md:min-h-9">
          <input type="checkbox" className="accent-foreground" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
          Remember for next time
        </label>
        <button type="button" className={`${pillClass} ml-auto`} disabled={!category || file.isPending} onClick={submit}>
          File {p.count}
        </button>
      </div>
      {file.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {file.error.message}
        </p>
      )}
    </li>
  );
}

/** Re-runs the import's categories over the statement rows (a rule added since files them). */
function Refile() {
  const refile = useRecategorize();
  return (
    <div className="flex flex-wrap items-center gap-2">
      <button type="button" className={pillClass} disabled={refile.isPending} onClick={() => refile.submit({})}>
        Re-file imported rows
      </button>
      {refile.data && (
        <p role="status" className="m-0 text-body-sm text-muted-foreground">
          {refile.data.recategorized === 0 ? "No imported rows changed." : `${refile.data.recategorized} imported ${refile.data.recategorized === 1 ? "row" : "rows"} re-filed.`}
        </p>
      )}
      {refile.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {refile.error.message}
        </p>
      )}
    </div>
  );
}

/**
 * Money › Spending › Sort by payee: the payees behind the last year's uncategorised payments, most
 * money first, each filed in one go (every row the list counted, in the same window), remembered for
 * next time unless unticked. The list and the suggestions come from the server (`rules::payees`).
 */
export default function PayeesPage() {
  const payees = usePayees();
  const list = payees.data?.payees ?? [];
  const [all, setAll] = useState(false);
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <div className="flex flex-col gap-1">
        <BackLink to="/money/transactions">Spending</BackLink>
        <h1 className="m-0 text-page-title text-foreground">Sort by payee</h1>
      </div>
      {payees.error && <Panel role="alert">{payees.error.message}</Panel>}
      {payees.isPending && <CardsSkeleton label="Loading payees" />}
      {payees.data && (
        <section aria-labelledby="payees-h" className="flex flex-col gap-3">
          <SectionHead id="payees-h" title="Uncategorised payees" note={`${inr(payees.data.total_uncategorized_paise)} uncategorised in the last year`} />
          <Panel as="div" className="py-1 md:py-2">
            {list.length === 0 ? (
              <p className="m-0 py-3 text-body-md text-muted-foreground">Every payment of the last year is filed.</p>
            ) : (
              <ul className="m-0 list-none p-0">
                {(all ? list : list.slice(0, 8)).map((p) => (
                  <Payee key={p.payee} p={p} />
                ))}
              </ul>
            )}
            {!all && list.length > 8 && (
              <button type="button" className={`${pillClass} my-3`} onClick={() => setAll(true)}>
                Show all {list.length}
              </button>
            )}
          </Panel>
          <Refile />
        </section>
      )}
      <Remembered />
    </main>
  );
}
