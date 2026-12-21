import { Link } from "react-router-dom";

import { Panel, SectionHead } from "@/components/ui/panel";
import { cn } from "@/utils/cn";
import { inr } from "@/money/format";
import type { WeekBrief } from "@/services/generated";

/** An outlined mark when not yet reached, a filled one when it is. */
function Tick({ done, children }: { done: boolean; children: string }) {
  return (
    <li className="flex min-h-11 items-center gap-3 text-body-md text-foreground">
      <span aria-hidden className={cn("h-3 w-3 shrink-0 rounded-pill border border-foreground", done && "bg-foreground")} />
      <span className="font-mono tabular-nums">{children}</span>
    </li>
  );
}

/** This week's three ticks, and the treat jar when Stage 4's jar sends one. Links to the week. */
export function WeekTicks({ week, treatJarPaise }: { week: WeekBrief; treatJarPaise: number | null }) {
  return (
    <Panel aria-labelledby="week-h" className="flex flex-col gap-2">
      <SectionHead id="week-h" title="This week" note={<Link to="/me/week" viewTransition className="inline-flex min-h-11 items-center text-foreground underline underline-offset-2">Open the week</Link>} />
      <ul className="m-0 flex list-none flex-col p-0">
        <Tick done={week.gym_days >= week.gym_target}>{`Gym ${week.gym_days} of ${week.gym_target}`}</Tick>
        <Tick done={week.healthy_days >= week.healthy_target}>{`Ate healthy ${week.healthy_days} of ${week.healthy_target}`}</Tick>
        <li className="flex min-h-11 items-center gap-3 text-body-md text-foreground">
          <span aria-hidden className={cn("h-3 w-3 shrink-0 rounded-pill border border-foreground", week.money_tracked && week.within_means && "bg-foreground")} />
          <span className="font-mono tabular-nums">Within means</span>
          <span className="text-muted-foreground">{!week.money_tracked ? "not tracked" : week.within_means ? "✓" : "–"}</span>
        </li>
      </ul>
      {treatJarPaise != null && treatJarPaise > 0 && <p className="m-0 font-mono text-body-md tabular-nums text-foreground">{`Treat jar ${inr(treatJarPaise)}`}</p>}
    </Panel>
  );
}
