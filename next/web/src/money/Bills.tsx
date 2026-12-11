import { Chip, Panel, SectionHead } from "@/components/ui/panel";
import type { Upcoming } from "@/services/generated";
import { inr, shortDate } from "./format";

/** Bills and fixed payments still to come, in date order. */
export function Bills({ upcoming }: { upcoming: Upcoming[] }) {
  if (upcoming.length === 0) return null;
  const total = upcoming.reduce((s, u) => s + u.amount_paise, 0);
  return (
    <section aria-labelledby="bills-h" className="flex flex-col gap-3">
      <SectionHead id="bills-h" title="Bills and fixed payments" note={inr(total)} />
      <Panel as="div" className="p-0 md:p-0">
        <ul className="m-0 list-none divide-y divide-separator p-0">
          {upcoming.map((u, i) => (
            <li key={`${u.date}-${u.label}-${i}`} className="flex items-center justify-between gap-3 px-4 py-3 md:px-6">
              <span className="flex min-w-0 items-center gap-3">
                <Chip>{shortDate(u.date)}</Chip>
                <span className="truncate text-body-md text-foreground">{u.label}</span>
              </span>
              <span className="font-mono text-body-md tabular-nums text-foreground">{inr(u.amount_paise)}</span>
            </li>
          ))}
        </ul>
      </Panel>
    </section>
  );
}
