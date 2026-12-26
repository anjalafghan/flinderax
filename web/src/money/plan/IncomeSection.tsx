import { useState } from "react";

import { Button } from "@/components/ui/button";
import { Panel, SectionHead } from "@/components/ui/panel";
import type { IncomeOut } from "@/services/generated";
import { BudgetList } from "../BudgetList";
import { useAccounts } from "../api";
import { ordinal } from "../fixed/words";
import { inr } from "../format";
import { IncomeSheet } from "./IncomeSheet";
import { useIncomes } from "./api";

export function IncomeSection() {
  const { data: incomes, error } = useIncomes();
  const { data: accounts = [] } = useAccounts();
  const [editing, setEditing] = useState<IncomeOut | "new" | null>(null);
  return (
    <section aria-labelledby="income-h" className="flex flex-col gap-3">
      <SectionHead as="h3" id="income-h" title="Income" />
      <Panel as="div" className="flex flex-col gap-4">
        <p className="m-0 text-body-sm text-muted-foreground">Your next payday sets the "until" date for what is left to spend.</p>
        {error && <p role="alert" className="text-body-sm text-accent-red">{error.message}</p>}
        {incomes && incomes.length === 0 && <p className="m-0 text-body-md text-muted-foreground">No income yet. Add your salary.</p>}
        {incomes && incomes.length > 0 && (
          <BudgetList rows={incomes} label="Income" className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {(income) => {
              const into = accounts.find((a) => a.account_id === income.account_id)?.name;
              return (
                <li key={income.income_id}>
                  <button type="button" aria-label={`Edit ${income.label}`} aria-haspopup="dialog" className="flex min-h-11 w-full flex-col gap-1 py-3 text-left" onClick={() => setEditing(income)}>
                    <span className="max-w-full truncate text-body-md font-medium text-foreground">{income.label}</span>
                    <span className="text-body-sm text-muted-foreground">
                      <span className="font-mono tabular-nums">{inr(income.amount_paise)}</span> on the {ordinal(income.day_of_month)}
                      {into ? `, into ${into}` : ""}
                    </span>
                  </button>
                </li>
              );
            }}
          </BudgetList>
        )}
        <Button className="self-start" onClick={() => setEditing("new")}>Add income</Button>
      </Panel>
      {editing && <IncomeSheet income={editing === "new" ? undefined : editing} onDone={() => setEditing(null)} />}
    </section>
  );
}
