import { useState } from "react";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { toast } from "@/components/ui/toast";
import { inr } from "../format";
import { type PayeeRow, useCategorizePayee, usePayees, useRecategorize } from "./api";
import { CATEGORIES, categoryLabel } from "./categories";

// The server refuses these for a whole payee: they are filed one row at a time.
const BULK_CATEGORIES = CATEGORIES.filter((c) => !["uncategorized", "office_travel", "transfer"].includes(c.value));

/**
 * Payees with spending that has no category yet: pick one and every untagged row of that payee is
 * filed at once; "Remember" keeps a rule so the next text or statement line comes in tagged. Also
 * "Re-file imported rows", which re-runs the import's categories on the statement rows.
 */
export function UncategorisedPayees() {
  const payees = usePayees();
  const refile = useRecategorize();
  const list = payees.data?.payees ?? [];
  return (
    <section aria-labelledby="payees-h" className="flex flex-col gap-3">
      <SectionHead id="payees-h" title="Uncategorised payees" note={list.length > 0 ? `${list.length} payees` : undefined} />
      <Panel as="div" className="flex flex-col gap-3">
        {payees.isLoading ? null : list.length === 0 ? (
          <p className="m-0 text-body-md text-muted-foreground">No payee is waiting for a category.</p>
        ) : (
          <div className="flex flex-col">
            {list.map((p) => (
              <PayeeLine key={p.payee} p={p} />
            ))}
          </div>
        )}
        <div className="flex flex-wrap items-center gap-2 border-t border-separator pt-3">
          <button type="button" className={pillClass} disabled={refile.isPending} onClick={() => refile.submit({})}>
            Re-file imported rows
          </button>
          {refile.data && (
            <p role="status" className="m-0 text-body-sm text-muted-foreground">
              {refile.data.recategorized === 0
                ? "No imported rows changed."
                : `${refile.data.recategorized} imported ${refile.data.recategorized === 1 ? "row" : "rows"} re-filed.`}
            </p>
          )}
          {refile.error && (
            <p role="alert" className="m-0 text-body-sm text-accent-red">
              {refile.error.message}
            </p>
          )}
        </div>
      </Panel>
    </section>
  );
}

function PayeeLine({ p }: { p: PayeeRow }) {
  const file = useCategorizePayee();
  const [category, setCategory] = useState(p.suggestion && BULK_CATEGORIES.some((c) => c.value === p.suggestion) ? p.suggestion : "");
  const [remember, setRemember] = useState(false);
  const go = () => {
    if (!category) return;
    file.submit({ payee: p.payee, category, ...(remember ? { remember: true } : {}) }, (r) => toast(`${r.updated} filed under ${categoryLabel(category)}`));
  };
  return (
    <div role="group" aria-label={p.payee} className="flex flex-col gap-2 border-b border-separator py-3 last:border-b-0">
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 flex-col gap-0.5">
          <p className="m-0 truncate text-label-md text-foreground">{p.payee}</p>
          <p className="m-0 truncate text-body-sm text-muted-foreground">
            {p.count} {p.count === 1 ? "payment" : "payments"}, last on {p.last_on}
          </p>
        </div>
        <p className="m-0 shrink-0 font-mono text-metric-md tabular-nums text-foreground">{inr(p.paise)}</p>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <Select
          aria-label={`Category for all of ${p.payee}`}
          value={category}
          onChange={(e) => setCategory(e.target.value)}
          className="h-11 w-auto min-w-40 md:h-9 text-label-md md:text-label-md"
        >
          <option value="">Choose a category</option>
          {BULK_CATEGORIES.map((c) => (
            <option key={c.value} value={c.value}>
              {c.label}
            </option>
          ))}
        </Select>
        <label className="flex min-h-11 items-center gap-1.5 text-body-sm text-muted-foreground">
          <input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
          Remember for this payee
        </label>
        <button type="button" className={pillClass} disabled={!category || file.isPending} onClick={go}>
          File all
        </button>
      </div>
      {file.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {file.error.message}
        </p>
      )}
    </div>
  );
}
