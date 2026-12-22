import { CardsSkeleton } from "@/components/ui/skeleton";
import { Link, useSearchParams } from "react-router-dom";

import { PageTitle } from "@/components/ui/page-title";
import { Kpi, Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { against } from "@/money/format";
import { formatINR } from "@/utils/money";
import { useReview } from "./api";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** "30 Oct" from "2026-10-30": the day is the server's, only its words are made here. */
const dayWords = (iso: string) => `${Number(iso.slice(8, 10))} ${MONTHS[Number(iso.slice(5, 7)) - 1]}`;

function Row({ label, paise, note }: { label: string; paise: number; note?: string }) {
  return (
    <tr className="border-t border-separator first:border-t-0">
      <th scope="row" className="py-2 pr-4 text-left text-body-md font-normal text-foreground">
        {label}
        {note && <span className="block text-label-sm text-muted-foreground">{note}</span>}
      </th>
      <td className="py-2 text-right font-mono text-body-md tabular-nums">{formatINR(paise)}</td>
    </tr>
  );
}

/** Month review: the last finished pay period in money in and money out, as the server worked it out. */
export default function Review() {
  const [params] = useSearchParams();
  const q = useReview(params.get("start") ?? undefined);
  const r = q.data;
  return (
    <main id="main" tabIndex={-1} className="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-4 py-6 md:px-8 md:py-8">
      <PageTitle title="Month review" sub={r ? `${dayWords(r.start)} to ${dayWords(r.end)}` : undefined} />
      {q.error && <Panel role="alert">{q.error.message}</Panel>}
      {q.isPending && <CardsSkeleton label="Loading the month" />}
      {r && (
        <>
          <Panel as="div" className="flex flex-col gap-2">
            {r.sentences.length === 0 ? (
              <p className="m-0 text-body-md text-muted-foreground">Nothing was recorded in this pay period.</p>
            ) : (
              r.sentences.map((s) => (
                <p key={s} className="m-0 text-body-lg text-foreground">
                  {s}
                </p>
              ))
            )}
          </Panel>
          <section aria-label="Against the period before" className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            {(
              [
                ["Came in", r.income_paise, r.before?.income_paise],
                ["Spent", r.spent_paise, r.before?.spent_paise],
                ["Moved to savings", r.moved_to_savings_paise, r.before?.moved_to_savings_paise],
              ] as const
            ).map(([label, now, then]) => (
              <Kpi key={label} label={label} value={formatINR(now)} note={then == null ? undefined : `${against(now, then)} the period before`} />
            ))}
          </section>
          <div className="grid gap-3 md:grid-cols-2">
            <Panel as="div" className="flex flex-col gap-3">
              <SectionHead title="Against the plan" as="h3" />
              <table className="w-full border-collapse">
                <tbody>
                  <Row label="Planned" paise={r.planned_income_paise} note="What the plan expected to come in" />
                  <Row label="Allowance" paise={r.allowance_paise} />
                  {r.dates_spent_paise != null && <Row label="Dates spent" paise={r.dates_spent_paise} />}
                  {r.dates_allowance_paise != null && <Row label="Dates allowance" paise={r.dates_allowance_paise} />}
                  <Row label="Planned move" paise={r.planned_move_paise} />
                </tbody>
              </table>
            </Panel>
            <Panel as="div" className="flex flex-col gap-3">
              <SectionHead title="Where it went" as="h3" />
              {r.top.length === 0 ? (
                <p className="m-0 text-body-md text-muted-foreground">No spending to show.</p>
              ) : (
                <table className="w-full border-collapse">
                  <tbody>
                    {r.top.map((c) => (
                      <Row key={c.category} label={c.category} paise={c.paise} />
                    ))}
                  </tbody>
                </table>
              )}
            </Panel>
            {r.goals.length > 0 && (
              <Panel as="div" className="flex flex-col gap-3 md:col-span-2">
                <SectionHead title="Goals" as="h3" />
                <table className="w-full border-collapse">
                  <tbody>
                    {r.goals.map((g) => (
                      <Row key={g.name} label={g.name} paise={g.added_paise} note={`${formatINR(g.saved_paise)} of ${formatINR(g.target_paise)}`} />
                    ))}
                  </tbody>
                </table>
              </Panel>
            )}
          </div>
          <nav aria-label="Pay periods" className="flex flex-wrap gap-3">
            {r.previous && (
              <Link to={`/me/review?start=${r.previous}`} className={pillClass}>
                Previous period
              </Link>
            )}
            {r.next && (
              <Link to={`/me/review?start=${r.next}`} className={pillClass}>
                Next period
              </Link>
            )}
          </nav>
        </>
      )}
    </main>
  );
}
