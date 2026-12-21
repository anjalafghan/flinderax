import { Panel, SectionHead } from "@/components/ui/panel";
import type {
  AccountFunding,
  GapImpact,
  GapRecovery,
  GoalOut,
} from "@/services/generated";
import { inr, monthAndYear } from "../format";

/** Under a goal whose money is partly promised elsewhere: what it counts and what still has to come. */
export function AwaitingLine({ goal }: { goal: GoalOut }) {
  const f = goal.funding;
  if (!f || f.awaiting_paise <= 0) return null;
  return (
    <p className="m-0 font-mono text-body-sm tabular-nums text-muted-foreground">
      {inr(f.allocated_paise)} allocated · {inr(f.awaiting_paise)} awaiting
      funding
    </p>
  );
}

/** "Fully funded by Jan 2028, in time for Mar 2028." — said unless it is already fully funded. */
export function ForecastLine({ goal }: { goal: GoalOut }) {
  const f = goal.funding?.forecast;
  if (!f || f.outlook === "done") return null;
  return (
    <p
      className={`m-0 text-body-sm ${
        f.outlook === "late" ? "text-foreground" : "text-muted-foreground"
      }`}
    >
      {f.text}
    </p>
  );
}

/** "savings backup by January 2028" for the goals a way of closing the gap changes. */
function dates(
  impact: GapImpact[],
  pick: (i: GapImpact) => string | null
): string {
  return impact
    .map((i) => {
      const d = pick(i);
      return `${i.name} fully funded ${
        d ? `by ${monthAndYear(d)}` : "not within 5 years"
      }`;
    })
    .join("; ");
}

function Row({ label, value }: { label: string; value: number }) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-1.5">
      <dt className="text-body-sm text-muted-foreground">{label}</dt>
      <dd className="m-0 font-mono text-body-sm tabular-nums text-foreground">
        {inr(value)}
      </dd>
    </div>
  );
}

/** One account holding less than it promises: the three figures, and the three ways it closes. */
function Gap({
  r,
  account,
}: {
  r: GapRecovery;
  account: AccountFunding | undefined;
}) {
  const reduce = r.reduce
    .map((x) => `${x.name} by ${inr(x.paise)}`)
    .join(" and ");
  const changes = (pick: (i: GapImpact) => string | null) =>
    r.impact.filter((i) => pick(i) !== i.as_is);
  return (
    <Panel as="div" className="flex flex-col gap-3">
      <SectionHead as="h3" id={`gap-${r.account_id}`} title={r.name} />
      {account && (
        <dl className="m-0 divide-y divide-separator">
          <Row label="In the account" value={account.balance_paise} />
          <Row
            label="Promised to cards, bills and goals"
            value={account.allocated_paise}
          />
          <Row label="Awaiting funding" value={r.transfer_paise} />
        </dl>
      )}
      <p className="m-0 text-body-sm text-foreground">
        Cards and bills are paid first, then the emergency fund, then planned
        spending, then other safety money, so what is missing falls on the last
        of these.
      </p>
      <ul
        aria-label={`Ways to close ${r.name}'s gap`}
        className="m-0 flex list-none flex-col gap-2 p-0 text-body-sm"
      >
        <li>
          <span className="text-foreground">Wait. </span>
          <span className="text-muted-foreground">
            {r.from_savings_by
              ? `The savings your goals don't take close it by ${monthAndYear(
                  r.from_savings_by
                )}, if you make the monthly move.`
              : "Monthly savings won't close it on their own."}
          </span>
        </li>
        <li>
          <span className="text-foreground">
            Move {inr(r.transfer_paise)} in from another account,{" "}
          </span>
          <span className="text-muted-foreground">
            only if you really have it.
            {changes((i) => i.after_transfer).length > 0 &&
              ` Then ${dates(
                changes((i) => i.after_transfer),
                (i) => i.after_transfer
              )}.`}
          </span>
        </li>
        {reduce && (
          <li>
            <span className="text-foreground">Or lower {reduce} </span>
            <span className="text-muted-foreground">
              to what is really there: on the goal, Put money in with a minus
              amount.
              {changes((i) => i.after_reduce).length > 0 &&
                ` Then ${dates(
                  changes((i) => i.after_reduce),
                  (i) => i.after_reduce
                )}.`}
            </span>
          </li>
        )}
      </ul>
      <p className="m-0 text-body-sm text-muted-foreground">
        Joy never moves money or lowers a goal by itself.
      </p>
    </Panel>
  );
}

/** Every account whose goals are not all backed by cash (none when everything is). */
export function FundingGaps({
  recovery,
  accounts,
}: {
  recovery: GapRecovery[];
  accounts: AccountFunding[];
}) {
  if (recovery.length === 0) return null;
  return (
    <section aria-label="Awaiting funding" className="flex flex-col gap-3">
      {recovery.map((r) => (
        <Gap
          key={r.account_id}
          r={r}
          account={accounts.find((a) => a.account_id === r.account_id)}
        />
      ))}
    </section>
  );
}
