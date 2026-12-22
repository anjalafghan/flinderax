import { useEffect, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select } from "@/components/ui/select";
import { Panel } from "@/components/ui/panel";
import type { Profile, PlanningOut, Policy, Flows } from "@/services/generated";
import { useWrite } from "../api";

function Group({ id, title, note, children }: { id?: string; title: string; note: string; children: ReactNode }) {
  return (
    <fieldset id={id && `assume-${id}`} className="scroll-mt-24 min-w-0 border-t border-separator py-4">
      <legend className="pr-3 text-card-title">{title}</legend>
      <p className="mb-4 text-body-sm text-muted-foreground">{note}</p>
      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">{children}</div>
    </fieldset>
  );
}
const label = "flex min-w-0 flex-col gap-1 text-body-sm font-medium";
const empty: Policy = { name: "", kind: "health", renewal: "", terms: "", cover: "", premium: "", deductible: "", employer: false };
type MoneyField = { [K in keyof Profile]: Profile[K] extends string ? K : never }[keyof Profile];

/** The assumptions, opened at the part `at` names ("tax"), or from the top. */
export function Editor({ initial, at = "", close }: { initial: PlanningOut; at?: string; close: (saved: boolean) => void }) {
  useEffect(() => {
    if (at) document.getElementById(`assume-${at}`)?.scrollIntoView?.({ block: "start" });
  }, [at]);
  const [f, set] = useState(() => ({
    ...initial.profile,
    liquid_deposits: initial.profile.liquid_deposits.filter((id) => initial.deposits.some(([key]) => key === id)),
  }));
  const [revision] = useState(initial.revision);
  const [month] = useState(initial.review.wealth.month);
  const [flows, setFlows] = useState<Flows | null>(() => initial.history.find((h) => h.month === month)?.flows ?? null);
  const flowField = (key: keyof Flows, title: string) => (
    <label className={label}>
      {title} (₹)
      <Input
        inputMode="decimal"
        placeholder="0"
        value={flows?.[key] ?? ""}
        onChange={(e) => setFlows((prev) => prev && { ...prev, [key]: e.target.value })}
      />
    </label>
  );
  const save = useWrite<{ profile: Profile; revision: number; flows: Flows | null; month: string }, number>("/api/money/planning", [
    ["goals"],
  ]);
  const change = (patch: Partial<Profile>) => set((prev) => ({ ...prev, ...patch }));
  const money = (key: MoneyField, title: string) => (
    <label className={label}>
      {title} (₹)
      <Input inputMode="decimal" placeholder="0" value={f[key]} onChange={(e) => change({ [key]: e.target.value })} />
    </label>
  );
  const number = (key: keyof Profile, title: string, max: number, min = 0, rate = false) => (
    <label className={label}>
      {title}
      <Input
        type="number"
        min={min}
        max={max}
        step={rate ? "any" : 1}
        defaultValue={Number(f[key]) / (rate ? 100 : 1)}
        onChange={(e) => change({ [key]: Math.round(Number(e.target.value) * (rate ? 100 : 1)) })}
      />
    </label>
  );
  const patchPolicy = (idx: number, p: Partial<Policy>) =>
    change({ policies: f.policies.map((item, j) => (idx === j ? { ...item, ...p } : item)) });
  return (
    <Panel>
      <form
        aria-label="Financial assumptions"
        className="flex flex-col gap-4"
        onSubmit={(e) => {
          e.preventDefault();
          save.submit({ profile: f, revision, flows, month }, () => close(true));
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="text-card-title">Your assumptions</h2>
          <Button type="button" variant="secondary" disabled={save.isPending} onClick={() => close(false)}>
            Cancel
          </Button>
        </div>
        <p className="text-body-sm">
          Use current rupees. Blank amounts count as zero. Saving records this month’s balance sheet and updates the tax hold. It never
          moves bank money.
        </p>
        <Group
          id="safety"
          title="Safety cushion"
          note="Enter total monthly essentials including household bills, food, health and transport. Exclude card instalments. Joy uses at least the Needs budget and adds card instalments separately."
        >
          {money("essentials", "Monthly essentials")}
          {number("target_months", "Target months", 24, 1)}
          {money("revolving", "Interest-bearing part of card balances")}
          {initial.deposits.map(([id, name]) => (
            <label className="flex min-h-11 items-center gap-2 text-body-sm" key={id}>
              <input
                type="checkbox"
                checked={f.liquid_deposits.includes(id)}
                onChange={(e) =>
                  change({
                    liquid_deposits: e.target.checked ? [...f.liquid_deposits, id] : f.liquid_deposits.filter((x) => x !== id),
                  })
                }
              />
              I can access {name} for emergencies
            </label>
          ))}
        </Group>
        <Group
          id="insurance"
          title="Insurance needs"
          note="Use lump-sum cover targets. For life cover, Joy adds existing debt, dependant support and future needs, then deducts assets available to survivors."
        >
          {money("health_target", "Personal health target")}
          {money("parents_target", "Parents’ health target")}
          {money("disability_target", "Disability target")}
          {money("support", "Present value of dependant support")}
          {money("future_needs", "Essential future commitments")}
          {money("available_for_family", "Assets available to survivors")}
        </Group>
        {f.policies.map((policy, index) => (
          <Group
            key={index}
            title={`Policy ${index + 1}`}
            note="Keep premiums in Fixed payments. These details are for the coverage review only."
          >
            <label className={label}>
              Name
              <Input required maxLength={80} value={policy.name} onChange={(e) => patchPolicy(index, { name: e.target.value })} />
            </label>
            <label className={label}>
              Protection
              <Select value={policy.kind} onChange={(e) => patchPolicy(index, { kind: e.target.value })}>
                {["health", "parents", "life", "disability", "motor", "other"].map((k) => (
                  <option value={k} key={k}>
                    {k}
                  </option>
                ))}
              </Select>
            </label>
            {(["cover", "premium", "deductible"] as const).map((k) => (
              <label className={label} key={k}>
                {k === "cover" ? "Sum insured" : k === "premium" ? "Annual premium" : "Deductible"} (₹)
                <Input inputMode="decimal" value={policy[k]} onChange={(e) => patchPolicy(index, { [k]: e.target.value })} />
              </label>
            ))}
            <label className={label}>
              Renewal date
              <Input type="date" value={policy.renewal} onChange={(e) => patchPolicy(index, { renewal: e.target.value })} />
            </label>
            <label className={label}>
              Co-pay, exclusions and waiting periods
              <Input maxLength={300} value={policy.terms} onChange={(e) => patchPolicy(index, { terms: e.target.value })} />
            </label>
            <label className="flex min-h-11 items-center gap-2 text-body-sm">
              <input type="checkbox" checked={policy.employer} onChange={(e) => patchPolicy(index, { employer: e.target.checked })} />
              Employer policy
            </label>
            <Button type="button" variant="secondary" onClick={() => change({ policies: f.policies.filter((_, j) => j !== index) })}>
              Remove policy {index + 1}
            </Button>
          </Group>
        ))}
        <Button
          type="button"
          className="mb-4 self-start"
          variant="secondary"
          onClick={() => change({ policies: [...f.policies, empty] })}
        >
          Add policy
        </Button>
        <Group
          id="tax"
          title="Tax reserve"
          note="Use your annual estimate including salary, interest and gains. Joy holds the positive balance after TDS and advance payments in the spending account until you update it. This can reduce optional savings or spending money. Exclude tax already budgeted elsewhere."
        >
          <label className={label}>
            Tax year
            <Input placeholder="2026–27" maxLength={20} value={f.tax_year} onChange={(e) => change({ tax_year: e.target.value })} />
          </label>
          {money("tax_estimate", "Annual tax estimate")}
          {money("tds", "Paid and expected TDS")}
          {money("advance", "Other tax already paid")}
          <label className={label}>
            Next payment or review
            <Input type="date" value={f.tax_due} onChange={(e) => change({ tax_due: e.target.value })} />
          </label>
        </Group>
        <Group
          id="retirement"
          title="Retirement"
          note="Use after-tax annual rates. The defaults are illustrations. Include EPF and other retirement assets once. Monthly contributions here are projections, so keep the actual payments in your budget."
        >
          {number("age", "Current age (0 to leave unset)", 99)}
          {number("retire", "Retire at", 100, 1)}
          {number("through", "Fund through age", 110, 2)}
          {money("retirement_spend", "Monthly expenses in today’s money")}
          {money("retirement_assets", "Retirement assets")}
          {money("equity_exposure", "Equity within retirement assets")}
          {money("investing", "Monthly contribution")}
          {money("pension", "Monthly pension at retirement, inflation-linked")}
          {number("inflation_bps", "Annual inflation (%)", 30, 0, true)}
          {number("return_bps", "Return before retirement (%)", 30, 0, true)}
          {number("pension_bps", "Return in retirement (%)", 30, 0, true)}
          {number("step_bps", "Annual contribution increase (%)", 30, 0, true)}
          {money("purchase", "What if I spend this lump sum today?")}
          {money("extra_income", "What if I invest more each month?")}
        </Group>
        <Group
          title="Other assets and debts"
          note="Only include balances outside Joy accounts, cards and retirement assets. Exclude tax and any equity already included in retirement."
        >
          {money("equity", "Other equity")}
          {money("other_investments", "Other investments")}
          {money("other_assets", "Property and other assets")}
          {money("other_debt", "Other outstanding loan principal")}
        </Group>
        <Group
          title="Changes since the previous review"
          note="Optional totals since the last saved month. Use actual payments and investment transfers, including retirement accounts. Exclude transfers between investments. These figures only explain the change in balances."
        >
          <label className="flex min-h-11 items-center gap-2 text-body-sm">
            <input
              type="checkbox"
              checked={flows !== null}
              onChange={(e) => setFlows(e.target.checked ? { invested: "", withdrawn: "", principal: "", interest: "" } : null)}
            />
            Include actual payments in the {month} snapshot
          </label>
          {flows && (
            <>
              {flowField("invested", "Added to investments")}
              {flowField("withdrawn", "Withdrawn from investments")}
              {flowField("principal", "Loan principal repaid")}
              {flowField("interest", "Interest paid")}
            </>
          )}
        </Group>
        {save.error && (
          <p role="alert" className="text-accent-red">
            {save.error.message}
          </p>
        )}
        <div className="sticky bottom-0 flex flex-wrap gap-2 border-t border-separator bg-card py-3">
          <Button type="submit" disabled={save.isPending}>
            Save financial review
          </Button>
          <Button type="button" variant="secondary" disabled={save.isPending} onClick={() => close(false)}>
            Cancel changes
          </Button>
        </div>
      </form>
    </Panel>
  );
}
